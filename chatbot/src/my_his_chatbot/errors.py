"""แปลง exception เป็น HTTP response — ที่เดียวของทั้งแอป (docs/python-guidelines.md ข้อ 3, เทียบ backend/src/error.rs).

โค้ดชั้นใน (service, llm_client) raise exception ที่มีความหมายเชิงธุรกิจ เช่น ``LlmTimeout`` โดยไม่รู้เรื่อง HTTP
ไฟล์นี้ตัดสินว่าแต่ละชนิดเป็น status อะไร และผู้เรียกเห็นข้อความอะไร — main.py เรียก ``register_error_handlers`` ตอนสร้างแอป

ข้อความใน response สั้นและกลาง ๆ ไม่มีรายละเอียดทางเทคนิค ไม่มีข้อความแชต (รายละเอียดอยู่ใน log ฝั่ง llm_client แล้ว)
"""

from fastapi import FastAPI, Request, status
from fastapi.exceptions import RequestValidationError
from fastapi.responses import JSONResponse

from my_his_chatbot.chat import LlmError, LlmTimeout


def register_error_handlers(app: FastAPI) -> None:
    @app.exception_handler(RequestValidationError)
    async def invalid_request(request: Request, exc: RequestValidationError) -> JSONResponse:
        # ค่าปริยายของ FastAPI ใส่ "input" (ค่าที่ส่งมา = ข้อความแชตที่อาจมีข้อมูลผู้ป่วย) กลับไปใน error ด้วย
        # จึงเขียน handler เองให้เหลือแค่ "ผิดที่ไหน ผิดแบบไหน" (ข้อ 20)
        errors = [{"loc": error["loc"], "type": error["type"], "msg": error["msg"]} for error in exc.errors()]
        return JSONResponse(status_code=status.HTTP_422_UNPROCESSABLE_CONTENT, content={"detail": errors})

    @app.exception_handler(LlmError)
    async def llm_failed(request: Request, exc: LlmError) -> JSONResponse:
        # LlmTimeout เป็นลูกของ LlmError จึงเข้า handler นี้ด้วย — แยก 504 (รอนานเกิน) ออกจาก 502 (ปลายทางพัง)
        if isinstance(exc, LlmTimeout):
            return JSONResponse(
                status_code=status.HTTP_504_GATEWAY_TIMEOUT, content={"detail": "chat provider timed out"}
            )
        return JSONResponse(status_code=status.HTTP_502_BAD_GATEWAY, content={"detail": "chat provider failed"})
