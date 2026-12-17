"""ประกอบแอป FastAPI — ที่เดียวที่รู้จัก router ทุกตัว (เทียบ backend/src/app.rs).

gunicorn โหลด ``my_his_chatbot.main:app`` (gunicorn.conf.py); เทสเรียก ``create_app(Settings(...))`` เอง
"""

import logging
from collections.abc import AsyncGenerator
from contextlib import asynccontextmanager

import httpx2
from fastapi import FastAPI

from my_his_chatbot import chat, health
from my_his_chatbot.chat import MOCK_API_KEY
from my_his_chatbot.config import Settings
from my_his_chatbot.db import create_pool
from my_his_chatbot.errors import register_error_handlers

logger = logging.getLogger(__name__)


def create_app(settings: Settings | None = None) -> FastAPI:
    resolved = settings if settings is not None else Settings()

    @asynccontextmanager
    async def lifespan(app: FastAPI) -> AsyncGenerator[None]:
        logging.basicConfig(level=resolved.log_level.upper())
        # กันไว้ก่อน: logger ของ openai SDK ไม่ให้ลงระดับ DEBUG แม้ตั้ง CHATBOT_LOG_LEVEL=debug — SDK รุ่นนี้ไม่ log body
        # แต่ request/response ของ LLM คือข้อความแชต ห้ามมีโอกาสหลุดลง log (ข้อ 13, 20)
        logging.getLogger("openai").setLevel(max(logging.INFO, logging.getLogger().getEffectiveLevel()))
        app.state.settings = resolved
        app.state.db = None
        # โหมด mock: MockTransport ตอบแทน *ทุก* request ของ client ตัวนี้ (ตอนนี้มีแค่ LLM) — None = ออก network จริง
        transport = chat.mock_llm_transport() if resolved.llm_mode == "mock" else None
        logger.info("llm mode=%s", resolved.llm_mode)
        # httpx2 (ไม่ใช่ httpx) เพราะ openai SDK รุ่น 3 รับ http_client เป็น httpx2 เท่านั้น
        async with httpx2.AsyncClient(timeout=resolved.http_timeout_seconds, transport=transport) as http:
            app.state.http = http
            # SDK client ใช้ http ตัวเดียวกัน — ไม่ต้องปิดเอง: async with ข้างบนปิด connection ให้ตอนแอปหยุด
            api_key = MOCK_API_KEY if resolved.llm_api_key is None else resolved.llm_api_key.get_secret_value()
            app.state.llm = chat.create_client(
                http,
                base_url=resolved.llm_base_url,
                api_key=api_key,
                timeout_seconds=resolved.http_timeout_seconds,
            )
            if resolved.database_url is None:
                logger.info("database not configured; connection pool disabled")
                yield
                return
            pool = create_pool(resolved.database_url.get_secret_value())
            await pool.open()
            app.state.db = pool
            try:
                yield
            finally:
                await pool.close()

    app = FastAPI(
        title="my-his chatbot",
        lifespan=lifespan,
        # service ภายใน (เรียกผ่าน backend เท่านั้น) — ไม่เปิดหน้าเอกสาร API
        docs_url=None,
        redoc_url=None,
        openapi_url=None,
    )
    register_error_handlers(app)
    app.include_router(health.router)
    app.include_router(chat.router)
    return app


app = create_app()
