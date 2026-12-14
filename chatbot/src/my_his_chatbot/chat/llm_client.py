"""คุยกับ LLM ผ่าน HTTP — ไฟล์เดียวที่รู้ว่า request/response ของผู้ให้บริการ LLM หน้าตาเป็นอย่างไร.

ตอนนี้รูปแบบเป็นของ LLM ปลอม (mock_llm.py) พอเลือกผู้ให้บริการจริงแล้ว ให้แก้ ``CHAT_PATH``, ``LlmRequest``,
``LlmResponse`` ให้ตรง API ของเขา — ส่วนการเรียก, timeout และการแปลง error ในไฟล์นี้ใช้ต่อได้เลย

ห้าม import fastapi ที่นี่ (ข้อ 7) — ล้มเมื่อไรให้ raise exception ของโมดูลนี้ แล้ว errors.py แปลงเป็น HTTP status เอง
"""

import logging
import time

import httpx
from pydantic import BaseModel, Field, SecretStr, ValidationError

logger = logging.getLogger(__name__)

CHAT_PATH = "/v1/chat"


class LlmError(Exception):
    """เรียก LLM ไม่สำเร็จ: ต่อไม่ติด, LLM ตอบ error, หรือคำตอบผิดรูปแบบ — errors.py ตอบ 502."""


class LlmTimeout(LlmError):
    """LLM ไม่ตอบภายใน CHATBOT_HTTP_TIMEOUT_SECONDS — errors.py ตอบ 504."""


class LlmRequest(BaseModel):
    """body ที่ส่งไป LLM."""

    message: str = Field(repr=False)


class LlmResponse(BaseModel):
    """body ที่คาดว่า LLM ตอบกลับมา — ผิดรูปแบบ = ValidationError = LlmError."""

    reply: str = Field(repr=False)


async def complete(http: httpx.AsyncClient, *, base_url: str, api_key: SecretStr | None, message: str) -> str:
    """ส่งข้อความไป LLM แล้วคืนคำตอบ — raise LlmTimeout / LlmError ถ้าไม่สำเร็จ."""
    # API key ถูกเปิดออกจาก SecretStr ที่นี่ที่เดียว และไปอยู่แค่ใน header ของ request เท่านั้น
    headers = {} if api_key is None else {"Authorization": f"Bearer {api_key.get_secret_value()}"}
    # perf_counter วัดระยะเวลาไว้ใส่ log อย่างเดียว ไม่ใช่เวลาจริงที่ตรรกะใช้ (ข้อ 14 ห้ามแบบหลัง)
    # ไม่ใช้ response.elapsed เพราะ httpx ไม่ตั้งค่านี้ให้ response จาก MockTransport
    started = time.perf_counter()
    try:
        # await = ระหว่างรอ LLM ตอบ (อาจหลายวินาที) event loop ว่างไปรับ request อื่นได้ ไม่บล็อกทั้ง worker
        # timeout มาจาก httpx client ตัวกลางที่ lifespan สร้าง (CHATBOT_HTTP_TIMEOUT_SECONDS)
        response = await http.post(
            f"{base_url}{CHAT_PATH}",
            json=LlmRequest(message=message).model_dump(),
            headers=headers,
        )
        response.raise_for_status()  # 4xx/5xx → httpx.HTTPStatusError
        reply = LlmResponse.model_validate_json(response.content).reply
    except httpx.TimeoutException as err:
        # ต้องจับก่อน HTTPError เพราะ TimeoutException เป็นลูกของมัน
        logger.warning("llm call timed out")
        raise LlmTimeout from err
    except (httpx.HTTPError, ValidationError) as err:
        # log แค่ชนิดของ error — ตัว error (เช่น ValidationError) อาจมีคำตอบของ LLM ติดมา (ข้อ 13, 20)
        logger.warning("llm call failed: %s", type(err).__name__)
        raise LlmError from err

    # log แค่ metadata: สถานะและเวลาที่ใช้ — ห้าม log ข้อความหรือคำตอบ
    elapsed_ms = (time.perf_counter() - started) * 1000
    logger.info("llm call ok status=%d elapsed_ms=%d", response.status_code, elapsed_ms)
    return reply
