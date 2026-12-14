"""กฎธุรกิจของแชต — ชั้นกลางระหว่าง router (HTTP) กับ llm_client (คุยกับ LLM).

ตอนนี้แค่ส่งข้อความต่อให้ LLM แต่นี่คือที่ของกฎที่จะตามมา (chatbot/README.md งานถัดไป ข้อ 4) เช่น
system prompt และการคัดกรองข้อมูลระบุตัวผู้ป่วยก่อนส่งออกไปผู้ให้บริการภายนอก (ข้อ 20)

ห้าม import fastapi ที่นี่ (ข้อ 7) — ชั้นนี้ไม่รู้เรื่อง HTTP request/response
"""

import httpx

from my_his_chatbot.chat import llm_client
from my_his_chatbot.config import Settings


async def reply_to(http: httpx.AsyncClient, settings: Settings, message: str) -> str:
    """คำตอบของแชตต่อข้อความหนึ่งข้อความ — raise llm_client.LlmError / LlmTimeout ถ้า LLM ล้ม."""
    return await llm_client.complete(
        http,
        base_url=settings.llm_base_url,
        api_key=settings.llm_api_key,
        message=message,
    )
