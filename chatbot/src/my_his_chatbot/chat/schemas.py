"""รูปร่าง JSON ที่ API ``POST /chat`` รับและตอบ (DTO ของ API — docs/python-guidelines.md ข้อ 9, 12).

FastAPI อ่าน type ของพารามิเตอร์ใน router แล้ว validate body ด้วยโมเดลนี้ให้เอง
body ไม่ผ่าน → ตอบ 422 โดยไม่เข้าโค้ดของเราเลย (รูปแบบ error ดู errors.py)
"""

from typing import Annotated

from pydantic import BaseModel, ConfigDict, Field, StringConstraints
from pydantic.alias_generators import to_camel

# เพดานความยาวข้อความแชตชั่วคราว: กันข้อความยาวผิดปกติไปกิน token/หน่วยความจำของ LLM
# ค่าจริงยังไม่ตัดสิน (chatbot/README.md งานถัดไป ข้อ 4) — นับเป็นตัวอักษรหลังตัดช่องว่างหัวท้าย
MAX_MESSAGE_CHARS = 2000

# ข้อความที่ผู้ใช้พิมพ์: ตัดช่องว่างหัวท้ายก่อน แล้วต้องเหลืออย่างน้อย 1 ตัว และไม่เกินเพดาน
MessageText = Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=MAX_MESSAGE_CHARS)]


class ChatRequest(BaseModel):
    # extra="forbid": ส่งฟิลด์ที่ไม่รู้จักมา = 422 ทันที (พิมพ์ชื่อผิดไม่เงียบ)
    # alias_generator: ฟิลด์หลายคำจะเป็น camelCase ใน JSON ตามที่ตกลงกับ frontend (ข้อ 12)
    model_config = ConfigDict(extra="forbid", alias_generator=to_camel, populate_by_name=True)

    # repr=False: ข้อความแชตอาจมีข้อมูลผู้ป่วย — ห้ามโผล่ใน repr()/log (ข้อ 9)
    message: MessageText = Field(repr=False)


class ChatResponse(BaseModel):
    model_config = ConfigDict(alias_generator=to_camel, populate_by_name=True)

    reply: str = Field(repr=False)
