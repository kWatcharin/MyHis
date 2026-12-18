//! ผูก path กับ handler (ห้ามมีตรรกะธุรกิจ) — Router ตรวจแค่ว่า login แล้วหรือยัง (CurrentUser extractor)
//! ส่วนตรวจสิทธิ์ `ai_chat.view` อยู่ที่ service

use axum::routing::post;
use axum::Router;

use crate::ai_chat::handlers;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/ai/chat", post(handlers::chat))
}
