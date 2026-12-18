//! คุยกับ chatbot ผ่าน HTTP (ชั้นนี้เทียบเท่า repository ของโมดูลอื่น — ไม่รู้เรื่องสิทธิ์/HTTP ขาเข้า)
//! สัญญากับ chatbot: `POST {base}/chat` body `{"message": "..."}` → 200 `{"reply": "..."}`
//! (chatbot/src/my_his_chatbot/chat/schemas.py) — 4xx/5xx ของ chatbot ถือว่าใช้ไม่ได้ทั้งหมด
//!
//! error ไม่แนบข้อความแชต/คำตอบเด็ดขาด มีแค่ชนิดของปัญหา (timeout / ต่อไม่ได้ / status)

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// สั้นกว่า `TimeoutLayer` 10 วินาทีของทั้ง request (app.rs) — chatbot ช้าแล้วได้ 503 ของเราเอง ไม่ใช่ 408 จาก layer
/// ฝั่ง chatbot ควรตั้ง `CHATBOT_HTTP_TIMEOUT_SECONDS` ให้ต่ำกว่านี้ (แนะนำ 8) จะได้เลิกรอ LLM ก่อนเรา
pub const CHATBOT_TIMEOUT: Duration = Duration::from_secs(9);

#[derive(Debug, thiserror::Error)]
pub enum ChatbotError {
    #[error("chatbot did not answer in time")]
    Timeout,
    /// ต่อไม่ติด / ตัดกลางทาง / body ผิดรูปแบบ — เก็บแค่ข้อความของ reqwest ที่ตัด URL ออกแล้ว
    #[error("chatbot request failed: {0}")]
    Request(String),
    /// chatbot ตอบ 4xx/5xx (เช่น 502 = LLM ล้ม, 504 = LLM timeout)
    #[error("chatbot answered status {0}")]
    Status(u16),
}

impl From<reqwest::Error> for ChatbotError {
    fn from(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            ChatbotError::Timeout
        } else {
            ChatbotError::Request(err.without_url().to_string())
        }
    }
}

#[derive(Debug)]
pub struct ChatbotClient {
    client: reqwest::Client,
    chat_url: String,
}

impl ChatbotClient {
    /// `base_url` = `CHATBOT_URL` เช่น `http://chatbot:8000` (compose) หรือ `http://127.0.0.1:8082` (dev)
    pub fn new(base_url: &str) -> Result<Self, reqwest::Error> {
        let client = reqwest::Client::builder()
            .timeout(CHATBOT_TIMEOUT)
            .build()?;
        Ok(ChatbotClient {
            client,
            chat_url: format!("{}/chat", base_url.trim_end_matches('/')),
        })
    }

    /// ส่งข้อความหนึ่งข้อความ (ยังไม่ส่งประวัติบทสนทนา) แล้วคืนคำตอบของ chatbot
    pub async fn reply(&self, message: &str) -> Result<String, ChatbotError> {
        let response = self
            .client
            .post(&self.chat_url)
            .json(&ChatbotRequest { message })
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(ChatbotError::Status(response.status().as_u16()));
        }
        let body: ChatbotResponse = response.json().await?;
        Ok(body.reply)
    }
}

/// body ที่ส่งไป chatbot — ไม่ derive Debug: ถือข้อความแชต (ข้อ 9)
#[derive(Serialize)]
struct ChatbotRequest<'a> {
    message: &'a str,
}

/// body ที่ chatbot ตอบ — ไม่ derive Debug: ถือคำตอบของ LLM (ข้อ 9)
#[derive(Deserialize)]
struct ChatbotResponse {
    reply: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_url_is_base_plus_chat_path_with_or_without_trailing_slash() {
        for base in ["http://chatbot:8000", "http://chatbot:8000/"] {
            let client = ChatbotClient::new(base).unwrap();
            assert_eq!(client.chat_url, "http://chatbot:8000/chat");
        }
    }

    #[test]
    fn timeout_is_shorter_than_the_whole_request_timeout() {
        // TimeoutLayer ใน app.rs ตัดที่ 10 วินาที — ต้องเหลือเวลาให้เราตอบ 503 เอง
        assert!(CHATBOT_TIMEOUT < Duration::from_secs(10));
    }
}
