"""อ่าน environment variable ที่เดียวของ service (docs/python-guidelines.md ข้อ 15).

ตัวแปรทุกตัวขึ้นต้นด้วย ``CHATBOT_`` — compose ส่งเข้า container ผ่าน ``environment:`` ทีละตัว
ห้ามใช้ ``env_file: .env`` ของรากโปรเจกต์ เพราะไฟล์นั้นมี key เข้ารหัสข้อมูลผู้ป่วยและรหัสผ่าน DB
ตอนรันบนเครื่อง dev อ่าน ``chatbot/.env`` (git-ignore) เพิ่มได้ผ่าน python-dotenv ของ pydantic-settings
"""

from typing import Literal, Self
from urllib.parse import urlsplit

from pydantic import Field, SecretStr, model_validator
from pydantic_settings import BaseSettings, SettingsConfigDict

LogLevel = Literal["critical", "error", "warning", "info", "debug"]

# mock = ไม่ออกเน็ต: httpx2 ส่ง request ให้ LLM ปลอม (chat/mock_llm.py) ตอบแทน — ค่าปริยาย ใช้ตอนพัฒนา/เทส
# http = เรียก LLM จริงที่ llm_base_url ผ่าน openai SDK (API แบบ OpenAI — ตอนนี้ใช้ Groq)
LlmMode = Literal["mock", "http"]

# URL ปริยายของ LLM — โหมด mock ไม่ได้ต่อจริง (MockTransport ดักไว้ก่อน) และโดเมน .invalid ไม่มีวัน resolve ได้
# จึงออกเน็ตโดยบังเอิญไม่ได้ โหมด http ต้องตั้ง CHATBOT_LLM_BASE_URL เป็นค่าอื่นเสมอ
MOCK_LLM_BASE_URL = "http://mock-llm.invalid"


class Settings(BaseSettings):
    model_config = SettingsConfigDict(
        env_prefix="CHATBOT_",
        env_file=".env",
        env_file_encoding="utf-8",
        extra="ignore",
        # ตัวแปรที่ตั้งเป็นค่าว่าง (CHATBOT_DATABASE_URL= ใน .env.example / compose) = ไม่ได้ตั้ง ใช้ค่าปริยาย
        env_ignore_empty=True,
        frozen=True,
    )

    log_level: LogLevel = "info"

    # จำนวน worker ของ gunicorn (gunicorn.conf.py อ่านค่านี้) — เครื่องจริง 2 vCPU / 4 GB
    workers: int = Field(default=2, ge=1, le=8)

    # เพดานเวลาของทุกการเรียก HTTP ขาออก (LLM API ฯลฯ) — gunicorn `timeout` ไม่ได้จำกัดเวลาต่อ request
    http_timeout_seconds: float = Field(default=30.0, gt=0, le=300)

    # ไม่ตั้ง = ไม่เปิด connection pool (รอบวางโครงยังไม่ต่อ network `data`) — ดู chatbot/README.md งานถัดไป
    # SecretStr: กันรหัสผ่านใน URL หลุดผ่าน repr/log
    database_url: SecretStr | None = None

    # --- LLM (chat/llm_client.py) ---
    llm_mode: LlmMode = "mock"
    llm_base_url: str = MOCK_LLM_BASE_URL
    # ความลับ: ตั้งผ่าน env / chatbot/.env (git-ignore) เท่านั้น ห้าม hardcode — SecretStr กันหลุดผ่าน repr/log
    llm_api_key: SecretStr | None = None
    # ชื่อโมเดลของผู้ให้บริการ (ดูรายชื่อปัจจุบันที่ console.groq.com/docs/models) — โหมด mock ไม่สนค่านี้
    llm_model: str = Field(default="openai/gpt-oss-120b", min_length=1)

    @model_validator(mode="after")
    def _real_llm_needs_url_and_api_key(self) -> Self:
        # config ผิดต้องล้มตั้งแต่แอปเริ่ม ไม่ใช่รอไปล้มตอนมีคนแชตครั้งแรก (ข้อ 15)
        if self.llm_mode != "http":
            return self
        if self.llm_base_url == MOCK_LLM_BASE_URL:
            raise ValueError("CHATBOT_LLM_BASE_URL must be set when CHATBOT_LLM_MODE=http")
        # openai SDK ต่อ "/chat/completions" ท้าย base URL เอง — base URL จึงต้องจบที่ path ของเวอร์ชัน API
        # เช่น https://api.groq.com/openai/v1 ถ้าตั้งแค่ https://api.groq.com ทุกแชตจะได้ 404 ตอนรัน
        if not urlsplit(self.llm_base_url).path.rstrip("/").endswith("/v1"):
            raise ValueError(
                "CHATBOT_LLM_BASE_URL must end with the API version path, e.g. https://api.groq.com/openai/v1"
            )
        if self.llm_api_key is None:
            raise ValueError("CHATBOT_LLM_API_KEY must be set when CHATBOT_LLM_MODE=http")
        return self
