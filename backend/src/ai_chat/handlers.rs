//! แปลงผลลัพธ์และ error เป็น HTTP — การตรวจสิทธิ์/ข้อความอยู่ที่ service

use axum::extract::State;
use axum::Json;

use crate::ai_chat::dto::{ChatRequest, ChatResponse};
use crate::ai_chat::service;
use crate::auth::CurrentUser;
use crate::error::AppError;
use crate::state::AppState;

/// skip_all: ข้อความแชตต้องไม่เข้า span/log (ChatRequest redact Debug ไว้แล้ว แต่ไม่พึ่งชั้นเดียว)
#[tracing::instrument(skip_all)]
pub async fn chat(
    State(state): State<AppState>,
    current_user: CurrentUser,
    Json(payload): Json<ChatRequest>,
) -> Result<Json<ChatResponse>, AppError> {
    let reply = service::reply(state.chatbot.as_deref(), &current_user, &payload.message).await?;
    Ok(Json(ChatResponse { reply }))
}
