//! รูปแบบ JSON เข้า/ออกของ `POST /api/ai/chat` — ข้อความและคำตอบอาจมีข้อมูลผู้ป่วย จึงเขียน Debug เองให้ redact
//! (docs/rust-guidelines.md ข้อ 9) การตรวจค่า (trim, ไม่ว่าง, ความยาว) อยู่ที่ service

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatRequest {
    pub message: String,
}

impl std::fmt::Debug for ChatRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatRequest")
            .field("message", &"[redacted]")
            .finish()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatResponse {
    pub reply: String,
}

impl std::fmt::Debug for ChatResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatResponse")
            .field("reply", &"[redacted]")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_chat_text() {
        let request = ChatRequest {
            message: "user-typed-MARKER".to_string(),
        };
        let response = ChatResponse {
            reply: "llm-said-MARKER".to_string(),
        };
        let printed = format!("{request:?} {response:?}");
        assert!(!printed.contains("MARKER"), "{printed}");
        assert!(printed.contains("[redacted]"));
    }
}
