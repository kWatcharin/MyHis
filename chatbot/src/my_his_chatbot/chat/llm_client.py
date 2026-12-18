"""คุยกับ LLM ผ่าน openai SDK — ไฟล์เดียวที่รู้ว่า API ของผู้ให้บริการ LLM หน้าตาเป็นอย่างไร.

ผู้ให้บริการตอนนี้คือ Groq ซึ่งเปิด API แบบเดียวกับ OpenAI (``POST {base_url}/chat/completions``) จึงใช้ openai SDK ได้ตรง ๆ
SDK สร้างครั้งเดียวใน lifespan (main.py) บน httpx2 client ตัวกลาง — โหมด mock client ตัวนั้นมี MockTransport ดักไว้

ห้าม import fastapi ที่นี่ (ข้อ 7) — ล้มเมื่อไรให้ raise exception ของโมดูลนี้ แล้ว errors.py แปลงเป็น HTTP status เอง
"""

import logging
import time

import httpx2
import openai
from openai import AsyncOpenAI
from openai.types.chat import ChatCompletion, ChatCompletionMessageParam

logger = logging.getLogger(__name__)

# เพดาน token ของคำตอบ (รวมส่วน "คิด" ของโมเดลแบบ reasoning) — กันคำตอบยาวผิดปกติกินเวลาจนเกินเพดานของ backend
MAX_COMPLETION_TOKENS = 1024

# โมเดลแบบ reasoning (เช่น gpt-oss) คิดก่อนตอบ — "low" ให้ตอบไวพอสำหรับเพดาน request 10 วินาทีของ backend
REASONING_EFFORT = "low"

# โหมด mock ไม่มี key จริง แต่ SDK บังคับให้มีค่า — ค่านี้ไปถึงแค่ MockTransport ไม่ออกเน็ต
MOCK_API_KEY = "mock-no-key"


class LlmError(Exception):
    """เรียก LLM ไม่สำเร็จ: ต่อไม่ติด, LLM ตอบ error, หรือคำตอบผิดรูปแบบ — errors.py ตอบ 502."""


class LlmTimeout(LlmError):
    """LLM ไม่ตอบภายใน CHATBOT_HTTP_TIMEOUT_SECONDS — errors.py ตอบ 504."""


def create_client(http: httpx2.AsyncClient, *, base_url: str, api_key: str, timeout_seconds: float) -> AsyncOpenAI:
    """สร้าง SDK client ครั้งเดียวต่อ process (lifespan) — ห้ามสร้างใหม่ต่อ request (ข้อ 6).

    ห้ามใช้ตัวที่ได้แบบ ``async with`` หรือเรียก ``close()``: จะปิด ``http`` ที่ lifespan เป็นเจ้าของไปด้วย
    """
    return AsyncOpenAI(
        base_url=base_url,
        api_key=api_key,
        # ส่ง httpx2 client ตัวกลางให้ SDK ใช้ แทนที่ SDK จะสร้างของมันเอง → โหมด mock/เทสสลับ transport ได้
        http_client=http,
        # SDK ไม่ใช้ timeout ของ http_client (ค่าปริยายของ SDK คือ 600 วินาที) ต้องส่งเองทุกครั้ง
        timeout=timeout_seconds,
        # ไม่ retry: เวลารอรวมต้องคาดเดาได้ (backend ยอมรอแค่ไม่กี่วินาที) — ผู้ใช้กดส่งใหม่เองได้
        max_retries=0,
        # ไม่เปิด _strict_response_validation: Groq ส่ง service_tier="on_demand" ที่ type ของ OpenAI ไม่รู้จัก โหมด strict
        # จึงปฏิเสธทุกคำตอบ — ส่วนที่ใช้จริงตรวจเองใน _reply_text แทน
    )


def _reply_text(completion: object) -> str | None:
    """ข้อความคำตอบจาก chat completion — None ถ้าไม่มี/ผิดรูปแบบ.

    SDK โหมดไม่ strict ไม่ validate คำตอบ: body ที่ไม่ใช่ JSON ได้เป็นข้อความดิบ (str) และ JSON ผิดรูปได้ ChatCompletion
    ที่ขาดฟิลด์ (อ่านแล้ว AttributeError) จึงหยิบทีละชั้นด้วย getattr และตรวจชนิดเอง
    """
    if not isinstance(completion, ChatCompletion):
        return None
    choices = getattr(completion, "choices", None)
    if not isinstance(choices, list) or not choices:
        return None
    content = getattr(getattr(choices[0], "message", None), "content", None)
    return content if isinstance(content, str) and content else None


async def complete(llm: AsyncOpenAI, *, model: str, system_prompt: str, message: str) -> str:
    """ส่งข้อความไป LLM แล้วคืนคำตอบ — raise LlmTimeout / LlmError ถ้าไม่สำเร็จ."""
    messages: list[ChatCompletionMessageParam] = [
        {"role": "system", "content": system_prompt},
        {"role": "user", "content": message},
    ]
    # perf_counter วัดระยะเวลาไว้ใส่ log อย่างเดียว ไม่ใช่เวลาจริงที่ตรรกะใช้ (ข้อ 14 ห้ามแบบหลัง)
    started = time.perf_counter()
    try:
        # await = ระหว่างรอ LLM ตอบ (อาจหลายวินาที) event loop ว่างไปรับ request อื่นได้ ไม่บล็อกทั้ง worker
        completion = await llm.chat.completions.create(
            model=model,
            messages=messages,
            max_completion_tokens=MAX_COMPLETION_TOKENS,
            reasoning_effort=REASONING_EFFORT,
        )
    except openai.APITimeoutError as err:
        # ต้องจับก่อน APIError เพราะ APITimeoutError เป็นลูกของมัน
        logger.warning("llm call timed out")
        raise LlmTimeout from err
    except openai.APIError as err:
        # log แค่ชนิดของ error — ตัว error อาจมี body ที่ LLM ตอบ (ซึ่งอาจมีข้อความแชต) ติดมา (ข้อ 13, 20)
        logger.warning("llm call failed: %s", type(err).__name__)
        raise LlmError from err

    reply = _reply_text(completion)
    if reply is None:
        # ตอบ 200 แต่ไม่มีข้อความ/ผิดรูปแบบ (เช่น token หมดระหว่างโมเดลยัง "คิด" อยู่) — ถือว่าล้ม
        logger.warning("llm call returned no content")
        raise LlmError

    # log แค่ metadata: เวลาและจำนวน token — ห้าม log ข้อความหรือคำตอบ
    elapsed_ms = (time.perf_counter() - started) * 1000
    tokens = getattr(getattr(completion, "usage", None), "total_tokens", None)
    logger.info("llm call ok elapsed_ms=%d total_tokens=%s", elapsed_ms, tokens if isinstance(tokens, int) else "?")
    return reply
