# คู่มืออ่านโค้ด chatbot

สำหรับคนที่เปิดโฟลเดอร์ `chatbot/` ครั้งแรก อ่านตามลำดับในเอกสารนี้แล้วจะเห็นทั้ง **แนวคิด** (FastAPI ทำอะไรให้เรา
เราเขียนอะไรเอง) และ **โครงสร้าง** (ไฟล์ไหนรับผิดชอบอะไร ใครเรียกใคร) ใช้เวลาอ่านโค้ดจริงราว 30–45 นาที

ตอนนี้ service มีของจริงแค่ 2 endpoint: `GET /health` และ `POST /chat` ที่ตอบด้วย LLM ผ่าน **openai SDK** —
โหมด mock (ค่าปริยาย) ตอบด้วย LLM ปลอมในโปรเซส, โหมด http ตอบด้วย Groq จริง
กฎการเขียนโค้ดฉบับเต็มอยู่ที่ [`docs/python-guidelines.md`](../../docs/python-guidelines.md) (อ้างเป็น "ข้อ N" ในเอกสารนี้)

---

## 1. chatbot อยู่ตรงไหนในระบบ

```mermaid
flowchart LR
    phone["มือถือ / เบราว์เซอร์"] --> caddy["Caddy<br/>TLS"]
    caddy --> backend["backend Rust<br/>session · สิทธิ์ · audit"]
    backend -- "POST /api/ai/chat<br/>โมดูล ai_chat" --> chatbot["chatbot :8000<br/>FastAPI"]
    dev["curl / pytest<br/>บนเครื่อง dev"] --> chatbot
    chatbot -- "llm_mode = http<br/>openai SDK" --> llm["Groq<br/>API แบบ OpenAI"]
    chatbot -. "llm_mode = mock<br/>ไม่ออกเน็ต" .-> mock["mock_llm.py<br/>อยู่ในโปรเซสเดียวกัน"]
```

- chatbot เป็น service **ภายในล้วน** ทางเข้าเดียวคือ backend (ผ่าน network `chat`) จึงไม่มีโค้ด login/สิทธิ์ใน Python
- backend ส่งต่อมาจาก `POST /api/ai/chat` (`backend/src/ai_chat/` — ตรวจ session + สิทธิ์ `ai_chat.view`, รอไม่เกิน 9 วินาที)
  ตอนพัฒนาทดลองตรงได้ด้วย curl ที่ `127.0.0.1:8082` หรือรันเทส
- โหมด mock (ค่าปริยาย) ไม่มี request ไหนออกนอกเครื่อง ไม่ต้องมี API key

---

## 2. ลำดับการอ่านไฟล์

ไฟล์โค้ดอยู่ใต้ `src/my_his_chatbot/` ยกเว้นที่ระบุไว้ อ่านจากบนลงล่าง — ไฟล์หลังพึ่งความเข้าใจจากไฟล์ก่อน

| ลำดับ | ไฟล์ | อ่านเพื่อเข้าใจ | แนวคิด FastAPI / Python |
|---|---|---|---|
| 1 | [`pyproject.toml`](../pyproject.toml) | ใช้ library อะไร, ruff/pyrefly/pytest ตั้งไว้อย่างไร | โปรเจกต์ uv |
| 2 | [`config.py`](../src/my_his_chatbot/config.py) | ค่าทั้งหมดที่อ่านจาก env, ความลับเก็บเป็น `SecretStr`, ตรวจ config ตอนเริ่ม | Settings and Environment Variables |
| 3 | [`main.py`](../src/my_his_chatbot/main.py) | `create_app()` ประกอบแอป, `lifespan` สร้าง/ปิดของที่ใช้ทั้งโปรเซส | Lifespan Events, Bigger Applications |
| 4 | [`deps.py`](../src/my_his_chatbot/deps.py) | router ดึง Settings และ openai SDK client ที่ lifespan สร้างไว้ได้อย่างไร | Dependencies (`Depends`) |
| 5 | [`chat/schemas.py`](../src/my_his_chatbot/chat/schemas.py) | body ที่รับ/ตอบหน้าตาอย่างไร, กฎ validate ข้อความ | Pydantic models, Request Body |
| 6 | [`chat/router.py`](../src/my_his_chatbot/chat/router.py) | endpoint `POST /chat` — ชั้นเดียวที่รู้เรื่อง HTTP | Path operation, async/await |
| 7 | [`chat/service.py`](../src/my_his_chatbot/chat/service.py) | ชั้นกฎธุรกิจ (ตอนนี้บาง — เป็นที่วางกฎในอนาคต) | แยกชั้น |
| 8 | [`chat/llm_client.py`](../src/my_his_chatbot/chat/llm_client.py) | สร้าง SDK client, เรียก `chat.completions.create`, timeout, แปลง error, log แค่ metadata | async I/O ขาออก, Logging |
| 9 | [`chat/mock_llm.py`](../src/my_his_chatbot/chat/mock_llm.py) | LLM ปลอม (ตอบรูปแบบ OpenAI) ทำงานอย่างไรโดยไม่มี network | `httpx2.MockTransport` |
| 10 | [`errors.py`](../src/my_his_chatbot/errors.py) | exception กลายเป็น 422 / 502 / 504 ที่ไหน | Handling Errors |
| 11 | [`tests/conftest.py`](../tests/conftest.py) | fixture `settings` / `client`, ด่าน pyrefly ก่อนรันเทส | Testing, fixture |
| 12 | [`tests/test_chat.py`](../tests/test_chat.py) | เทสทุกพฤติกรรมของ `/chat` รวมทางล้ม | Testing Dependencies with Overrides |

`health/router.py` กับ `db/pool.py` อ่านข้ามได้ในรอบแรก (endpoint ตรวจชีพจร และ pool ของ DB ที่ยังไม่เปิดใช้)

---

## 3. ใครเรียกใคร (แผนผังการ import)

```mermaid
flowchart TD
    main["main.py<br/>create_app + lifespan"]
    config["config.py<br/>Settings"]
    deps["deps.py<br/>get_settings · get_llm_client"]
    errors["errors.py<br/>exception เป็น HTTP"]
    health["health/router.py<br/>GET /health"]
    subgraph chatpkg["chat/"]
        router["router.py<br/>POST /chat"]
        schemas["schemas.py<br/>ChatRequest · ChatResponse"]
        service["service.py<br/>reply_to"]
        llmclient["llm_client.py<br/>create_client · complete · LlmError · LlmTimeout"]
        mockllm["mock_llm.py<br/>LLM ปลอม"]
    end
    main --> config
    main --> errors
    main --> health
    main --> router
    main --> mockllm
    main --> llmclient
    router --> schemas
    router --> deps
    router --> service
    service --> llmclient
    mockllm --> llmclient
    errors --> llmclient
    deps --> config
```

ลูกศร = "import และใช้งาน" สังเกตว่า **ลูกศรไปทางเดียว** (ข้อ 7):

- `router → service → llm_client` ไม่มีการเรียกย้อน ชั้นในไม่รู้จักชั้นนอก
- `service.py` และ `llm_client.py` **ไม่ import fastapi** — ล้มเมื่อไรก็ raise exception ของตัวเอง แล้วให้ `errors.py` ตัดสินว่าเป็น HTTP status อะไร
- `main.py` เป็นที่เดียวที่รู้จักทุกชิ้นและประกอบเข้าด้วยกัน (เทียบ `backend/src/app.rs`)

---

## 4. ชีวิตของ request `POST /chat`

```mermaid
sequenceDiagram
    autonumber
    participant C as ผู้เรียก
    participant F as FastAPI
    participant R as chat/router.py
    participant S as chat/service.py
    participant L as chat/llm_client.py
    participant O as AsyncOpenAI (SDK)
    participant H as httpx2.AsyncClient
    participant M as mock_llm.py
    C->>F: POST /chat พร้อม JSON message
    F->>F: validate body ด้วย ChatRequest
    alt body ไม่ผ่าน
        F-->>C: 422 จาก errors.py ไม่ส่งข้อความกลับ
    end
    F->>F: Depends ดึง SDK client และ settings
    F->>R: chat(body, llm, settings)
    R->>S: await reply_to(llm, settings, message)
    S->>L: await complete(llm, model, system_prompt, message)
    L->>O: await chat.completions.create(...)
    O->>H: POST base_url + /chat/completions พร้อม Bearer key
    Note over L,H: ระหว่างรอคำตอบ event loop ว่าง<br/>worker เดียวกันรับ request อื่นต่อได้
    H->>M: MockTransport ส่งให้ _answer แทน network
    M-->>H: 200 พร้อม JSON chat completion
    H-->>O: response
    O-->>L: ตรวจ status + parse เป็น ChatCompletion
    L->>L: หยิบ choices[0].message.content
    L-->>S: reply
    S-->>R: reply
    R-->>F: ChatResponse(reply)
    F-->>C: 200 พร้อม JSON reply
```

จุดที่ควรสังเกตตอนอ่านโค้ดคู่กับแผนภาพ:

- **ขั้น 2 เราไม่ได้เขียนเอง** FastAPI อ่าน type `body: ChatRequest` ในพารามิเตอร์ของ `chat()` แล้ว validate ให้
  ถ้าไม่ผ่านจะไม่เข้าฟังก์ชันของเราเลย
- **ขั้น 3** FastAPI raise `RequestValidationError` แต่ตัว response 422 มาจาก handler ของเราใน `errors.py` (ตัดข้อความที่ส่งมาออก)
- **ขั้น 4** `Depends(get_llm_client)` ทำให้ router ได้ SDK client ตัวเดียวกับที่ lifespan สร้าง (ไม่สร้างใหม่ต่อ request — ข้อ 6)
- **ขั้น 8 คือหัวใจของ async** ถ้าใช้ SDK แบบ sync (`OpenAI`) ใน `async def` ทั้ง worker จะค้างจน LLM ตอบ
  `AsyncOpenAI` + `await` ปล่อย event loop ให้ทำงานอื่นระหว่างรอ
- **ขั้น 10 คือสิ่งเดียวที่ต่างจากของจริง** ในโหมด http ขั้นนี้คือ network จริงไป Groq — โค้ดใน `llm_client.py` ไม่ต้องเปลี่ยน
  เพราะ SDK ส่งทุก request ผ่าน httpx2 client ที่เราให้ไป (`http_client=`) ซึ่งโหมด mock มี `MockTransport` ดักไว้

---

## 5. เมื่อมีอะไรผิดพลาด

```mermaid
flowchart TD
    req["POST /chat"] --> valid{"body ผ่าน ChatRequest ไหม"}
    valid -- "ไม่ผ่าน" --> e422["RequestValidationError<br/>422 ส่งแค่ loc · type · msg"]
    valid -- "ผ่าน" --> llmcall["llm_client.complete"]
    llmcall --> result{"ผลการเรียก LLM"}
    result -- "สำเร็จ" --> ok["200 พร้อม reply"]
    result -- "openai.APITimeoutError" --> e504["LlmTimeout<br/>504 chat provider timed out"]
    result -- "ต่อไม่ติด · 4xx/5xx · JSON ผิดรูป · ไม่มี content" --> e502["LlmError<br/>502 chat provider failed"]
```

- SDK แปลง error ของ httpx2 เป็น `openai.APIError` ตระกูลเดียว (timeout = `APITimeoutError`, 4xx/5xx = `APIStatusError`,
  ส่วนคำตอบ 200 ที่ผิดรูป SDK ไม่ตรวจให้ (ปิดโหมด strict เพราะ Groq ส่งค่าที่ type ของ OpenAI ไม่รู้จัก) — `_reply_text()` ตรวจเอง
  แล้วถือเป็น `LlmError`)
- `llm_client.py` จับ error ของ SDK แล้วแปลงเป็น `LlmTimeout` / `LlmError` (ด้วย `raise ... from err`
  เก็บสาเหตุเดิมไว้ — ข้อ 3) และ log แค่ **ชนิด** ของ error
- `errors.py` เปลี่ยน exception เหล่านั้นเป็น response — ข้อความกลาง ๆ ไม่มีรายละเอียดทางเทคนิค
- **ทำไมต้องเขียน handler ของ 422 เอง:** ค่าปริยายของ FastAPI ส่ง `"input"` (ข้อความที่ผู้ใช้พิมพ์มา) กลับไปใน error
  แต่ข้อความแชตอาจมีข้อมูลผู้ป่วย จึงตัดเหลือแค่ "ผิดที่ไหน ผิดแบบไหน" (ข้อ 20)

---

## 6. ตอนแอปเริ่มและปิด

```mermaid
sequenceDiagram
    participant G as gunicorn หรือ scripts/dev.py
    participant A as create_app
    participant Cfg as Settings
    participant LS as lifespan
    G->>A: import my_his_chatbot.main
    A->>Cfg: Settings() อ่าน CHATBOT_* และ chatbot/.env
    Cfg-->>A: ค่าที่ผ่าน validator หรือ ValidationError ล้มทันที
    A->>A: register_error_handlers + include_router
    G->>LS: เริ่ม worker
    LS->>LS: เลือก transport ตาม llm_mode
    Note over LS: mock = MockTransport ของ mock_llm<br/>http = None คือออก network จริง
    LS->>LS: เปิด httpx2.AsyncClient เก็บใน app.state.http
    LS->>LS: สร้าง AsyncOpenAI บน client ตัวนั้น เก็บใน app.state.llm
    LS-->>G: yield แปลว่าพร้อมรับ request
    G->>LS: สั่งปิด worker
    LS->>LS: ปิด httpx2 client (SDK ใช้ตัวนี้ จึงไม่ต้องปิด SDK แยก)
```

- config ผิด (เช่น `CHATBOT_LLM_MODE=http` แต่ไม่ตั้ง `CHATBOT_LLM_BASE_URL` / `CHATBOT_LLM_API_KEY` หรือ base URL ไม่จบด้วย `/v1`)
  **ล้มตั้งแต่ตอนเริ่ม** ไม่ใช่ตอนมีคนแชตครั้งแรก (ข้อ 15)
- ของที่ใช้ร่วมทั้งโปรเซส (httpx2 client, SDK client, DB pool) สร้างใน `lifespan` และปิดเมื่อ worker ปิด — ไม่ใช่ตัวแปร global (ข้อ 5)

---

## 7. เทสทำงานอย่างไร

```mermaid
flowchart LR
    subgraph normal["fixture client"]
        t1["เทส"] --> app1["create_app + lifespan"] --> m1["mock_llm.py ตัวจริง"]
    end
    subgraph fake["client_with_fake_llm"]
        t2["เทส"] --> app2["create_app + lifespan"]
        app2 -- "dependency_overrides<br/>แทน get_llm_client" --> m2["fake LLM ที่เทสเขียนเอง<br/>timeout · 500 · JSON ผิด"]
    end
```

- ทุกเทสยิงผ่าน **แอปจริง** (`create_app(settings)` + `TestClient` ใน `with` เพื่อรัน lifespan — ข้อ 17)
- อยากจำลองกรณีที่ mock ปกติทำไม่ได้ (LLM timeout, ตอบ 500) ใช้ `app.dependency_overrides[get_llm_client]` สลับ SDK client
  เป็นตัวที่สร้างบน httpx2 client ที่คุยกับฟังก์ชันปลอมของเทส — นี่คือวิธีมาตรฐานของ FastAPI ในการเปลี่ยน dependency ตอนเทส
- `MockTransport` ไม่มี network จึงไม่มี timeout จริง เทส timeout ต้อง `raise httpx2.ReadTimeout` เอง
- เทสที่กันข้อมูลรั่ว: `test_too_long_message_is_rejected_without_echoing_it` (422 ไม่ echo), `test_chat_text_is_never_logged`
  (log ไม่มีข้อความแชต), `test_chat_models_hide_text_in_repr`, `test_llm_api_key_does_not_leak_through_repr`

---

## 8. แนวคิด → ดูที่ไหน

| แนวคิด | ไฟล์ | สิ่งที่ต้องดู |
|---|---|---|
| Pydantic models + validation | `chat/schemas.py` | `ChatRequest` (`extra="forbid"`, `StringConstraints`, `MAX_MESSAGE_CHARS`) |
| Request Body | `chat/router.py` | พารามิเตอร์ `body: ChatRequest` ของ `chat()` |
| Concurrency / async-await I/O | `chat/router.py`, `chat/llm_client.py` | `async def chat`, `await llm.chat.completions.create(...)`, client ตัวเดียวจาก lifespan |
| Settings / env / ความลับ | `config.py`, `.env.example` | `llm_mode`, `llm_model`, `llm_api_key: SecretStr`, validator `_real_llm_needs_url_and_api_key` |
| Handling Errors | `chat/llm_client.py`, `errors.py` | `LlmError` / `LlmTimeout`, `register_error_handlers` |
| Logging | `chat/llm_client.py`, `main.py` | `logger.info("llm call ok ...")` — log แค่เวลา/จำนวน token ห้ามข้อความ (ข้อ 13); logger `openai` ถูกกดไว้ที่ INFO |
| Testing | `tests/` | fixture `settings` / `client`, `client_with_fake_llm`, `pytest.mark.parametrize` |
| Bigger Applications | ทั้งโฟลเดอร์ | แพ็กเกจต่อฟีเจอร์ (`chat/`, `health/`), `APIRouter` + `include_router` ใน `main.py` |

---

## 9. ลองเอง

ใน `chatbot/` (ดูการติดตั้งใน [README](../README.md)):

```bash
uv run pytest -v                 # ตรวจ pyrefly ก่อน แล้วรันเทสทั้งหมด
uv run python scripts/dev.py     # dev server ที่ 127.0.0.1:8082 (ตรวจ pyrefly ก่อน start)

# อีกหน้าต่าง
curl -X POST http://127.0.0.1:8082/chat -H "content-type: application/json" -d '{"message":"hello"}'
# 200 {"reply":"(mock) ได้รับข้อความ: hello"}

curl -X POST http://127.0.0.1:8082/chat -H "content-type: application/json" -d '{"message":"   "}'
# 422 {"detail":[{"loc":["body","message"],"type":"string_too_short","msg":"String should have at least 1 character"}]}

curl -X POST http://127.0.0.1:8082/chat -H "content-type: application/json" -d '{"message":"hi","role":"admin"}'
# 422 {"detail":[{"loc":["body","role"],"type":"extra_forbidden","msg":"Extra inputs are not permitted"}]}
```

ดู log ของ dev server ไปด้วย จะเห็น `llm call ok elapsed_ms=... total_tokens=...` แต่ไม่เห็นข้อความที่ส่ง
(บน Windows ภาษาไทยใน `-d '...'` จะเพี้ยนเป็น `???` — ส่งจากไฟล์ UTF-8 ด้วย `--data-binary @msg.json`)

แบบฝึกหัดเล็ก ๆ ที่ช่วยให้เข้าใจเร็ว:

1. แก้ข้อความใน `mock_llm.py` แล้วดูว่าเทสไหนล้ม — เทสบอกพฤติกรรมที่คาดหวังไว้อย่างไร
2. ลดเพดานใน `MAX_MESSAGE_CHARS` แล้วยิง curl ข้อความยาว ๆ ดู response 422
3. ตั้งแค่ `CHATBOT_LLM_MODE=http` ใน `chatbot/.env` แล้ว start dev server — ดูว่าล้มตรงไหน ด้วยข้อความอะไร
   จากนั้นตั้ง `CHATBOT_LLM_BASE_URL=https://api.groq.com` (ไม่มี `/openai/v1`) แล้วดูว่าข้อความเปลี่ยนเป็นอะไร

---

## 10. ใช้ LLM จริง (Groq)

ใน `chatbot/.env` (git-ignore):

```bash
CHATBOT_LLM_MODE=http
CHATBOT_LLM_BASE_URL=https://api.groq.com/openai/v1
CHATBOT_LLM_API_KEY=<key จาก console.groq.com>
CHATBOT_HTTP_TIMEOUT_SECONDS=8
```

ตอนเปลี่ยนจาก mock ตัวโค้ดที่แก้มีแค่ `llm_client.py` (เปลี่ยนเป็น openai SDK), `mock_llm.py` (ตอบรูปแบบ OpenAI) และ
`main.py`/`deps.py` (สร้าง SDK client) — router, schemas, errors **ไม่ต้องแก้** นี่คือประโยชน์ของการแยกชั้นตั้งแต่ตอนยังเป็น mock

ยังไม่ทำ: ตัวคัดกรองข้อมูลระบุตัวผู้ป่วยก่อนส่งออก (`chat/service.py`, ข้อ 20), streaming, ส่งประวัติบทสนทนา

---

## 11. กฎที่ห้ามลืมเวลาแก้โค้ดในโฟลเดอร์นี้

- **ห้าม log / ใส่ใน error** ข้อความแชต คำตอบของ LLM ข้อมูลผู้ป่วย หรือความลับ — log แค่ metadata (ข้อ 13, 20)
- **ห้าม hardcode API key** — อ่านผ่าน `Settings` เท่านั้น ค่าจริงอยู่ใน `chatbot/.env` (git-ignore) หรือ env ของ container (ข้อ 15)
- ข้อความแชตใน model ต้องมี `max_length` และ `Field(repr=False)` (ข้อ 9)
- `service.py` / `llm_client.py` ห้าม import fastapi; exception → HTTP ทำใน `errors.py` ที่เดียว (ข้อ 3, 7)
- HTTP ขาออกใน `async def` ต้อง `await` ผ่าน httpx2 client ตัวกลาง (SDK ก็ใช้ตัวนี้) ห้ามใช้ library แบบ sync (ข้อ 6)
- `pyrefly check` ต้องผ่านก่อนรันทุกครั้ง — รันผ่าน `uv run pytest` / `uv run python scripts/dev.py` เท่านั้น (ข้อ 18)
