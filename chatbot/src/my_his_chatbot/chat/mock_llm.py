"""LLM ปลอมสำหรับ CHATBOT_LLM_MODE=mock (ค่าปริยาย) — ไม่ออกเน็ต ไม่ต้องมี API key.

``httpx2.MockTransport`` คือ "สาย" ของ httpx2 ที่แทนที่จะส่ง request ออก network ไปเรียกฟังก์ชัน Python แทน
lifespan (main.py) ใส่ transport นี้ให้ httpx2 client ตัวกลางที่ openai SDK ใช้ → ``llm_client.complete()`` ยังรันโค้ดจริง
ทุกบรรทัด (SDK สร้าง request, await, ตรวจ status, parse JSON) แค่ปลายทางเป็นฟังก์ชัน ``_answer`` ข้างล่างแทน Groq

ข้อควรรู้: MockTransport ไม่บังคับ timeout (ไม่มี network ให้รอ) — เทส timeout ต้อง raise เอง (tests/test_chat.py)
"""

import json

import httpx2


def _answer(request: httpx2.Request) -> httpx2.Response:
    """ทำตัวเป็นเซิร์ฟเวอร์ LLM แบบ OpenAI: อ่าน ``messages`` แล้วตอบ chat completion ที่ SDK parse ได้."""
    body = json.loads(request.content)
    asked = body["messages"][-1]["content"]
    completion = {
        "id": "chatcmpl-mock",
        "object": "chat.completion",
        "created": 0,
        "model": body["model"],
        "choices": [
            {
                "index": 0,
                "message": {"role": "assistant", "content": f"(mock) ได้รับข้อความ: {asked}"},
                "finish_reason": "stop",
            }
        ],
    }
    return httpx2.Response(200, json=completion)


def transport() -> httpx2.MockTransport:
    return httpx2.MockTransport(_answer)
