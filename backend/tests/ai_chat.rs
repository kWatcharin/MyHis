//! แชต AI `POST /api/ai/chat` (โมดูล ai_chat): ต้อง login + มีสิทธิ์ `ai_chat.view` แล้วส่งต่อข้อความไป chatbot
//! chatbot ล่ม/ช้า/ตอบ error = 503 และ error ไม่มีข้อความแชตติดกลับไป — chatbot เป็น server ปลอมในเครื่อง ไม่ยิง LLM จริง

mod common;

use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use common::{insert_user_with_password, login, send, test_app, test_app_with_chatbot};
use serde_json::{json, Value};
use sqlx::PgPool;

const PASSWORD: &str = "ai-chat-test-password-1";

/// ข้อความที่ chatbot ปลอมได้รับ (หลังผ่าน backend) ทุกครั้ง
type Received = Arc<Mutex<Vec<String>>>;

/// chatbot ปลอม — รูปแบบเดียวกับ chatbot จริง (`POST /chat` `{"message"}` → `{"reply"}`)
/// ข้อความ `fail` = ตอบ 502 แบบที่ chatbot ตอบเมื่อ LLM ล้ม, อื่น ๆ = ตอบ `echo: <ข้อความ>`
async fn fake_chatbot() -> (String, Received) {
    let received: Received = Arc::default();
    let log = received.clone();
    let router = Router::new().route(
        "/chat",
        post(move |Json(body): Json<Value>| {
            let log = log.clone();
            async move {
                let message = body["message"].as_str().unwrap_or_default().to_string();
                log.lock().unwrap().push(message.clone());
                if message == "fail" {
                    return (
                        StatusCode::BAD_GATEWAY,
                        Json(json!({ "detail": "chat provider failed" })),
                    );
                }
                (
                    StatusCode::OK,
                    Json(json!({ "reply": format!("echo: {message}") })),
                )
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (url, received)
}

async fn admin_cookie(app: &Router, pool: &PgPool) -> String {
    insert_user_with_password(pool, "admin.chat", PASSWORD, "admin").await;
    login(app, "admin.chat", PASSWORD).await.0
}

async fn chat(app: &Router, cookie: Option<&str>, body: Value) -> common::TestResponse {
    send(app, Method::POST, "/api/ai/chat", cookie, Some(body)).await
}

#[sqlx::test]
async fn message_is_trimmed_and_forwarded_and_the_reply_comes_back(pool: PgPool) {
    let (url, received) = fake_chatbot().await;
    let app = test_app_with_chatbot(pool.clone(), &url).await;
    let cookie = admin_cookie(&app, &pool).await;

    let response = chat(&app, Some(&cookie), json!({ "message": "  สวัสดี \n" })).await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body, json!({ "reply": "echo: สวัสดี" }));
    assert_eq!(*received.lock().unwrap(), vec!["สวัสดี".to_string()]);
}

#[sqlx::test]
async fn not_logged_in_is_rejected(pool: PgPool) {
    let (url, received) = fake_chatbot().await;
    let app = test_app_with_chatbot(pool, &url).await;

    let response = chat(&app, None, json!({ "message": "สวัสดี" })).await;

    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert!(received.lock().unwrap().is_empty());
}

#[sqlx::test]
async fn user_without_ai_chat_view_is_forbidden_and_chatbot_is_not_called(pool: PgPool) {
    let (url, received) = fake_chatbot().await;
    let app = test_app_with_chatbot(pool.clone(), &url).await;
    // role nurse ที่ seed ไว้ไม่มี ai_chat.view (migration ai_chat_page ให้แค่ admin)
    insert_user_with_password(&pool, "nurse.chat", PASSWORD, "nurse").await;
    let (cookie, _) = login(&app, "nurse.chat", PASSWORD).await;

    let response = chat(&app, Some(&cookie), json!({ "message": "สวัสดี" })).await;

    assert_eq!(response.status, StatusCode::FORBIDDEN);
    assert!(received.lock().unwrap().is_empty());
}

#[sqlx::test]
async fn empty_or_too_long_message_is_rejected_before_reaching_chatbot(pool: PgPool) {
    let (url, received) = fake_chatbot().await;
    let app = test_app_with_chatbot(pool.clone(), &url).await;
    let cookie = admin_cookie(&app, &pool).await;

    for message in [String::new(), "   \n".to_string(), "ก".repeat(2001)] {
        let response = chat(&app, Some(&cookie), json!({ "message": message })).await;
        assert_eq!(
            response.status,
            StatusCode::BAD_REQUEST,
            "{} chars",
            message.chars().count()
        );
    }
    assert!(received.lock().unwrap().is_empty());

    // ขอบบนพอดี 2,000 ตัวอักษร (นับตัวอักษร ไม่ใช่ไบต์ — "ก" ละ 3 ไบต์) ยังผ่าน
    let at_limit = chat(&app, Some(&cookie), json!({ "message": "ก".repeat(2000) })).await;
    assert_eq!(at_limit.status, StatusCode::OK);
}

#[sqlx::test]
async fn unknown_field_is_rejected(pool: PgPool) {
    let (url, received) = fake_chatbot().await;
    let app = test_app_with_chatbot(pool.clone(), &url).await;
    let cookie = admin_cookie(&app, &pool).await;

    let response = chat(
        &app,
        Some(&cookie),
        json!({ "message": "hi", "role": "system" }),
    )
    .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(received.lock().unwrap().is_empty());
}

#[sqlx::test]
async fn chatbot_error_becomes_503_without_echoing_the_message(pool: PgPool) {
    let (url, _) = fake_chatbot().await;
    let app = test_app_with_chatbot(pool.clone(), &url).await;
    let cookie = admin_cookie(&app, &pool).await;

    let response = chat(&app, Some(&cookie), json!({ "message": "fail" })).await;

    assert_eq!(response.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.body, json!({ "error": "chat is unavailable" }));
}

#[sqlx::test]
async fn unreachable_chatbot_becomes_503(pool: PgPool) {
    // จองพอร์ตแล้วปล่อย — ไม่มีใครฟังอยู่ = ต่อไม่ติด
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let app = test_app_with_chatbot(pool.clone(), &url).await;
    let cookie = admin_cookie(&app, &pool).await;

    let response = chat(&app, Some(&cookie), json!({ "message": "สวัสดี" })).await;

    assert_eq!(response.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.body, json!({ "error": "chat is unavailable" }));
}

#[sqlx::test]
async fn chat_without_chatbot_url_is_503_not_configured(pool: PgPool) {
    let app = test_app(pool.clone()).await;
    let cookie = admin_cookie(&app, &pool).await;

    let response = chat(&app, Some(&cookie), json!({ "message": "สวัสดี" })).await;

    assert_eq!(response.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.body, json!({ "error": "chat is not configured" }));
}
