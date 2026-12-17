//! เซิร์ฟเวอร์จริง (`GuardedListener` + `app::make_service`) ต้องส่ง IP ต้นทางของ connection ให้ handler — ถ้าสายตรงนี้หลุด
//! backend จะตัดสินไม่ได้ว่าเชื่อ X-Forwarded-For ไหม เทสอื่นใส่ peer ปลอมผ่าน extension จึงจับไม่ได้

mod common;

use std::time::Duration;

use my_his_backend::app;
use my_his_backend::conn_guard::{GuardedListener, IDLE_TIMEOUT};
use sqlx::PgPool;
use tokio::net::{TcpListener, TcpStream};

const PASSWORD: &str = "nurse-test-password-1";

/// ส่ง request แล้วอ่านจนเซิร์ฟเวอร์ปิด connection (`Connection: close`)
async fn exchange(stream: &TcpStream, request: &[u8]) -> String {
    let mut sent = 0;
    while sent < request.len() {
        stream.writable().await.unwrap();
        match stream.try_write(&request[sent..]) {
            Ok(n) => sent += n,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("write failed: {e}"),
        }
    }
    let mut out = Vec::new();
    loop {
        stream.readable().await.unwrap();
        let mut chunk = [0u8; 4096];
        match stream.try_read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[sqlx::test]
async fn the_real_server_records_the_connection_address_when_it_trusts_nobody(pool: PgPool) {
    common::insert_user_with_password(&pool, "nurse.one", PASSWORD, "nurse").await;
    let state = common::test_state_trusting(pool.clone(), "").await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let guarded = GuardedListener::new(listener, 4, IDLE_TIMEOUT);
    tokio::spawn(async move {
        axum::serve(guarded, app::make_service(state))
            .await
            .unwrap()
    });

    let body = format!(r#"{{"username":"nurse.one","password":"{PASSWORD}"}}"#);
    let request = format!(
        "POST /api/auth/login HTTP/1.1\r\nHost: test\r\nX-Forwarded-For: 203.0.113.50\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let stream = TcpStream::connect(address).await.unwrap();
    let response = tokio::time::timeout(
        Duration::from_secs(30),
        exchange(&stream, request.as_bytes()),
    )
    .await
    .expect("server did not answer");
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");

    let recorded: Option<String> =
        sqlx::query_scalar("select host(ip) from audit_log where action = 'login_succeeded'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(recorded.as_deref(), Some("127.0.0.1"));
}
