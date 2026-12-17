"""FastAPI dependency ที่ router ใช้ดึงของที่ lifespan สร้างไว้ (ใช้ได้เฉพาะชั้น router — ข้อ 7)."""

from typing import cast

from fastapi import HTTPException, Request, status
from openai import AsyncOpenAI
from psycopg_pool import AsyncConnectionPool

from my_his_chatbot.config import Settings


def get_settings(request: Request) -> Settings:
    """Settings ตัวที่ create_app ได้รับ (เทสส่งตัวของมันเองได้) — ไม่อ่าน env ใหม่ต่อ request."""
    return cast("Settings", request.app.state.settings)


def get_llm_client(request: Request) -> AsyncOpenAI:
    """openai SDK client ตัวเดียวของ process (สร้างบน httpx2 client ตัวกลางใน lifespan) — ห้ามสร้างใหม่ต่อ request (ข้อ 6)."""
    return cast("AsyncOpenAI", request.app.state.llm)


def get_db_pool(request: Request) -> AsyncConnectionPool:
    pool = cast("AsyncConnectionPool | None", request.app.state.db)
    if pool is None:
        # ไม่ได้ตั้ง CHATBOT_DATABASE_URL — endpoint ที่ต้องใช้ DB ตอบ 503 แทนการล้มตอนเริ่ม
        raise HTTPException(status_code=status.HTTP_503_SERVICE_UNAVAILABLE, detail="database not configured")
    return pool
