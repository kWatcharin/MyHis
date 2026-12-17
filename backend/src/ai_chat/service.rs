//! กฎของแชต AI: ตรวจสิทธิ์ `ai_chat.view` → ตรวจข้อความ → ส่งต่อ chatbot (ห้าม import Axum — handler แปลงเป็น HTTP)
//!
//! ยังไม่มีตัวคัดกรองข้อมูลระบุตัวผู้ป่วยก่อนส่งออก (CLAUDE.md ขอบเขตข้อมูล / chatbot README งานถัดไป ข้อ 4)
//! ตอนนี้มีแค่คำเตือนบนหน้าเว็บ — ข้อความออกไปผู้ให้บริการ LLM ภายนอกตามที่พิมพ์

use tracing::warn;

use crate::ai_chat::client::ChatbotClient;
use crate::auth::CurrentUser;
use crate::domain::{Action, Resource};

/// เพดานความยาวข้อความ (ตัวอักษร หลังตัดช่องว่างหัวท้าย) — ตรงกับ `MAX_MESSAGE_CHARS` ของ chatbot
/// (chatbot/src/my_his_chatbot/chat/schemas.py) ตรวจที่นี่ก่อนจะได้ไม่เสียรอบไป chatbot
pub const MAX_MESSAGE_CHARS: usize = 2000;

#[derive(Debug, thiserror::Error)]
pub enum AiChatError {
    #[error("forbidden")]
    Forbidden,
    #[error("{0}")]
    Validation(String),
    /// ไม่ได้ตั้ง `CHATBOT_URL` → 503
    #[error("chat is not configured")]
    NotConfigured,
    /// chatbot ต่อไม่ได้ / ช้าเกิน / ตอบ error (รวม LLM ล้ม) → 503 รายละเอียดอยู่ใน log
    #[error("chat is unavailable")]
    Unavailable,
}

pub async fn reply(
    chatbot: Option<&ChatbotClient>,
    actor: &CurrentUser,
    message: &str,
) -> Result<String, AiChatError> {
    if !actor.can(Resource::AiChat, Action::View) {
        return Err(AiChatError::Forbidden);
    }
    let message = message.trim();
    if message.is_empty() {
        return Err(AiChatError::Validation("message is required".to_string()));
    }
    if message.chars().count() > MAX_MESSAGE_CHARS {
        return Err(AiChatError::Validation(format!(
            "message must be at most {MAX_MESSAGE_CHARS} characters"
        )));
    }
    let chatbot = chatbot.ok_or(AiChatError::NotConfigured)?;
    chatbot.reply(message).await.map_err(|err| {
        // ChatbotError ไม่มีข้อความแชต/คำตอบ (client.rs) — log ได้
        warn!(error = %err, "chatbot call failed");
        AiChatError::Unavailable
    })
}
