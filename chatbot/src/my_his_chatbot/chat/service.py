"""กฎธุรกิจของแชต — ชั้นกลางระหว่าง router (HTTP) กับ llm_client (คุยกับ LLM).

ตอนนี้ใส่ system prompt แล้วส่งข้อความต่อให้ LLM ทีละข้อความ (ยังไม่ส่งประวัติบทสนทนา)
ที่นี่คือที่ของกฎที่จะตามมา (chatbot/README.md งานถัดไป) เช่น การคัดกรองข้อมูลระบุตัวผู้ป่วยก่อนส่งออก
ไปผู้ให้บริการภายนอก (ข้อ 20) — **ยังไม่มี** ตอนนี้มีแค่คำเตือนบนหน้าเว็บ

ห้าม import fastapi ที่นี่ (ข้อ 7) — ชั้นนี้ไม่รู้เรื่อง HTTP request/response
"""

from openai import AsyncOpenAI

from my_his_chatbot.chat import llm_client
from my_his_chatbot.config import Settings

# คำสั่งตั้งต้นที่ส่งไปก่อนข้อความของผู้ใช้ทุกครั้ง — กำหนดบทบาทและภาษาของคำตอบ
SYSTEM_PROMPT = (
    "คุณคือผู้ช่วยงานพยาบาลในเครื่องมือส่วนตัวชื่อ my-his ตอบเป็นภาษาไทย กระชับ ตรงประเด็น "
    "ถ้าเป็นการคำนวณทางคลินิกให้แสดงสูตรและหน่วยที่ใช้เสมอ และถ้าไม่แน่ใจให้บอกว่าไม่แน่ใจ"
)


async def reply_to(llm: AsyncOpenAI, settings: Settings, message: str) -> str:
    """คำตอบของแชตต่อข้อความหนึ่งข้อความ — raise llm_client.LlmError / LlmTimeout ถ้า LLM ล้ม."""
    return await llm_client.complete(
        llm,
        model=settings.llm_model,
        system_prompt=SYSTEM_PROMPT,
        message=message,
    )
