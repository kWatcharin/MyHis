"""ประกอบแอป FastAPI — ที่เดียวที่รู้จัก router ทุกตัว (เทียบ backend/src/app.rs).

gunicorn โหลด ``my_his_chatbot.main:app`` (gunicorn.conf.py); เทสเรียก ``create_app(Settings(...))`` เอง
"""

import logging
from collections.abc import AsyncGenerator
from contextlib import asynccontextmanager

import httpx
from fastapi import FastAPI

from my_his_chatbot import chat, health
from my_his_chatbot.config import Settings
from my_his_chatbot.db import create_pool
from my_his_chatbot.errors import register_error_handlers

logger = logging.getLogger(__name__)


def create_app(settings: Settings | None = None) -> FastAPI:
    resolved = settings if settings is not None else Settings()

    @asynccontextmanager
    async def lifespan(app: FastAPI) -> AsyncGenerator[None]:
        logging.basicConfig(level=resolved.log_level.upper())
        app.state.settings = resolved
        app.state.db = None
        # โหมด mock: MockTransport ตอบแทน *ทุก* request ของ client ตัวนี้ (ตอนนี้มีแค่ LLM) — None = ออก network จริง
        transport = chat.mock_llm_transport() if resolved.llm_mode == "mock" else None
        logger.info("llm mode=%s", resolved.llm_mode)
        async with httpx.AsyncClient(timeout=resolved.http_timeout_seconds, transport=transport) as http:
            app.state.http = http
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
