//! Thin entrypoint — logic จริงอยู่ใน lib.rs และโมดูลย่อย (แยกไว้เพื่อให้ backend/tests/ เรียก
//! router ตัวจริงได้ผ่าน crate lib แทนที่จะเรียก main.rs ซึ่งเป็นคนละ crate)
//! อนุญาต unwrap()/expect() เฉพาะที่นี่ตอนเริ่มระบบ (docs/rust-guidelines.md ข้อ 2)

use std::sync::Arc;

use my_his_backend::ai_chat::ChatbotClient;
use my_his_backend::auth;
use my_his_backend::config::Config;
use my_his_backend::sql_console::{self, SqlConsole};
use my_his_backend::state::AppState;
use my_his_backend::turnstile::Turnstile;
use my_his_backend::{app, conn_guard, db, password};

#[tokio::main]
async fn main() {
    // ปริยาย info (ไม่ใช่ error ของ EnvFilter::from_default_env) — บรรทัด warn ที่เจ้าของพึ่ง (Turnstile test key, IP ชนเพดาน login,
    // ตาราง IP เต็ม, ที่อยู่ที่ไม่ใช่ public) ต้องโผล่โดยไม่ต้องตั้ง RUST_LOG; ตั้ง RUST_LOG ทับได้เสมอ
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let config = Config::from_env().expect("invalid configuration");

    let pool = db::create_pool(&config.database_url)
        .await
        .expect("failed to connect to database");

    db::run_migrations(&pool)
        .await
        .expect("failed to run migrations");

    // hash คงที่ตอน startup ใช้ตอน login ไม่พบ username เพื่อความ timing-safe
    // (docs/auth-design.md ข้อ 6) — argon2 บล็อก thread จริง ต้องอยู่ใน spawn_blocking เสมอ
    let dummy_password_hash: Arc<str> = tokio::task::spawn_blocking(password::dummy_hash)
        .await
        .expect("dummy hash task panicked")
        .expect("failed to compute dummy password hash")
        .into();

    auth::bootstrap_first_admin(&pool, &config)
        .await
        .expect("failed to bootstrap first admin user");

    let turnstile = match &config.turnstile {
        Some(turnstile_config) => {
            let turnstile =
                Turnstile::new(turnstile_config).expect("failed to build Turnstile HTTP client");
            if turnstile.uses_test_key() {
                tracing::warn!("Turnstile uses Cloudflare test keys: login is not protected");
            }
            Some(Arc::new(turnstile))
        }
        None => {
            tracing::warn!("Turnstile disabled: TURNSTILE_SITE_KEY/TURNSTILE_SECRET_KEY not set");
            None
        }
    };

    // หน้า SQL: สร้าง/อัปเดต role อ่านอย่างเดียว + sync grant หลัง migration (ตารางใหม่ต้องอยู่ใน allowlist ก่อนถึงเห็น)
    let sql_console = match &config.sql_console_db_password {
        Some(password) => {
            let console = SqlConsole::new(
                pool.connect_options().as_ref(),
                sql_console::READER_ROLE,
                password,
            )
            .expect("invalid SQL console role");
            sql_console::setup(&pool, &console)
                .await
                .expect("failed to set up the SQL console database role");
            Some(Arc::new(console))
        }
        None => {
            tracing::info!("SQL console disabled: SQL_CONSOLE_DB_PASSWORD not set");
            None
        }
    };

    // แชต AI: ไม่ตั้ง CHATBOT_URL = ปิด (POST /api/ai/chat ตอบ 503) — backend ไม่รอ chatbot ตอนเริ่ม (chatbot ล่มต้องไม่ล้มระบบหลัก)
    let chatbot = match &config.chatbot_url {
        Some(url) => Some(Arc::new(
            ChatbotClient::new(url).expect("failed to build chatbot HTTP client"),
        )),
        None => {
            tracing::info!("AI chat disabled: CHATBOT_URL not set");
            None
        }
    };

    let bind_addr = config.bind_addr;
    let state = AppState {
        pool,
        config: Arc::new(config),
        dummy_password_hash,
        turnstile,
        sql_console,
        chatbot,
        unknown_login_audit: Arc::new(auth::AuditBudget::default()),
        login_ip_budget: Arc::new(auth::IpBudget::default()),
        login_success_budget: Arc::new(auth::UserBudget::default()),
    };

    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .expect("failed to bind address");

    tracing::info!(%bind_addr, "starting server");

    // ด่านระดับ connection: cap จำนวน + ตัด connection ที่เงียบ (axum::serve เปล่าไม่มี timeout — conn_guard.rs)
    let listener = conn_guard::GuardedListener::new(
        listener,
        conn_guard::MAX_CONNECTIONS,
        conn_guard::IDLE_TIMEOUT,
    );

    axum::serve(listener, app::make_service(state))
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
