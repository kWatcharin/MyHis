"""HTTP endpoint ของแชต — ชั้นนอกสุด: รับ request, ดึงของที่ต้องใช้ผ่าน Depends, เรียก service, ตอบ response.

ไม่มี try/except ที่นี่: ถ้า LLM ล้ม exception จะลอยขึ้นไปให้ handler ใน errors.py แปลงเป็น 502/504
"""

from typing import Annotated

from fastapi import APIRouter, Depends
from openai import AsyncOpenAI

from my_his_chatbot.chat import service
from my_his_chatbot.chat.schemas import ChatRequest, ChatResponse
from my_his_chatbot.config import Settings
from my_his_chatbot.deps import get_llm_client, get_settings

router = APIRouter()


@router.post("/chat")
async def chat(
    body: ChatRequest,  # FastAPI validate JSON body ด้วย ChatRequest ก่อนเข้าฟังก์ชันนี้ ไม่ผ่าน = 422
    llm: Annotated[AsyncOpenAI, Depends(get_llm_client)],
    settings: Annotated[Settings, Depends(get_settings)],
) -> ChatResponse:
    # async def + await: ระหว่างรอ LLM worker เดียวกันยังรับ request อื่นต่อได้
    # (ถ้าใช้ def ธรรมดา + HTTP client แบบ sync FastAPI ต้องโยนไปรันใน thread pool แทน)
    reply = await service.reply_to(llm, settings, body.message)
    return ChatResponse(reply=reply)
