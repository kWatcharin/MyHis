//! หน้าร้านของโมดูล ai_chat — แชต AI ของหน้า `/ai/chat` (สิทธิ์ `ai_chat.view`)
//!
//! backend เป็นทางเข้าเดียวของ chatbot (service Python ใน `chatbot/`, อยู่วง `chat` ที่หน้าเว็บมองไม่เห็น):
//! `POST /api/ai/chat` → ตรวจ session + สิทธิ์ → `client.rs` ส่งต่อไป `POST {CHATBOT_URL}/chat` → ตอบคำตอบกลับ
//! ไม่แตะ DB และไม่เก็บข้อความ — ข้อความแชตอาจมีข้อมูลผู้ป่วย ห้าม log / ใส่ใน error (docs/rust-guidelines.md ข้อ 13, 20)

mod client;
mod dto;
mod handlers;
mod routes;
pub mod service;

pub use client::ChatbotClient; // AppState ถือไว้ (main.rs / tests/common สร้าง)
pub(crate) use routes::router; // จุดเดียวที่ app.rs รู้จักโมดูลนี้
pub use service::AiChatError; // error.rs แปลงเป็น AppError ที่เดียว
