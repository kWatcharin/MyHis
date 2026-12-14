"""LLM ปลอมสำหรับ CHATBOT_LLM_MODE=mock (ค่าปริยาย) — ไม่ออกเน็ต ไม่ต้องมี API key.

``httpx.MockTransport`` คือ "สาย" ของ httpx ที่แทนที่จะส่ง request ออก network ไปเรียกฟังก์ชัน Python แทน
lifespan (main.py) ใส่ transport นี้ให้ httpx client ตัวกลาง → ``llm_client.complete()`` ยังรันโค้ดจริงทุกบรรทัด
(สร้าง request, await, ตรวจ status, parse JSON) แค่ปลายทางเป็นฟังก์ชัน ``_answer`` ข้างล่างแทนเซิร์ฟเวอร์ LLM

ข้อควรรู้: MockTransport ไม่บังคับ timeout ของ httpx (ไม่มี network ให้รอ) — เทส timeout ต้อง raise เอง (tests/test_chat.py)
"""

import httpx

from my_his_chatbot.chat.llm_client import LlmRequest, LlmResponse


def _answer(request: httpx.Request) -> httpx.Response:
    """ทำตัวเป็นเซิร์ฟเวอร์ LLM: อ่าน body แบบเดียวกับที่ LLM จริงอ่าน แล้วตอบรูปแบบที่ llm_client คาดไว้."""
    asked = LlmRequest.model_validate_json(request.content)
    answer = LlmResponse(reply=f"(mock) ได้รับข้อความ: {asked.message}")
    return httpx.Response(200, json=answer.model_dump())


def transport() -> httpx.MockTransport:
    return httpx.MockTransport(_answer)
