"""เทสของ POST /chat — ยิงผ่านแอปจริง (create_app + lifespan) ตาม docs/python-guidelines.md ข้อ 17.

มี LLM ให้เทส 2 แบบ:
- fixture ``client``: ใช้ LLM ปลอมตัวจริงของแอป (chat/mock_llm.py) ที่ lifespan ต่อไว้ — เหมือนรัน dev server
- ``client_with_fake_llm``: สลับ openai SDK client ด้วย ``app.dependency_overrides`` ให้คุยกับ LLM ปลอมที่เทสเขียนเอง
  ใช้จำลองกรณีที่ mock ปกติทำไม่ได้ เช่น timeout, 500, คำตอบผิดรูป — SDK ยังรันโค้ดจริงทุกบรรทัด
"""

import json
import logging
from collections.abc import AsyncGenerator, Callable, Generator
from contextlib import contextmanager

import httpx2
import pytest
from fastapi.testclient import TestClient
from openai import AsyncOpenAI
from pydantic import SecretStr

from my_his_chatbot.chat import MOCK_API_KEY, create_client
from my_his_chatbot.chat.llm_client import MAX_COMPLETION_TOKENS, REASONING_EFFORT
from my_his_chatbot.chat.schemas import MAX_MESSAGE_CHARS, ChatRequest, ChatResponse
from my_his_chatbot.chat.service import SYSTEM_PROMPT
from my_his_chatbot.config import Settings
from my_his_chatbot.deps import get_llm_client
from my_his_chatbot.main import create_app

# LLM ปลอมของแต่ละเทส: รับ request ที่ SDK ส่งออก แล้วคืน response (หรือ raise) ตามกรณีที่อยากจำลอง
FakeLlm = Callable[[httpx2.Request], httpx2.Response]

FAKE_BASE_URL = "https://llm.test/v1"
FAKE_API_KEY = "test-llm-key"


@contextmanager
def client_with_fake_llm(settings: Settings, fake_llm: FakeLlm) -> Generator[TestClient]:
    """แอปจริงทั้งตัว ยกเว้น SDK client ที่ router ได้รับ — ถูกแทนด้วยตัวที่ส่ง request ทุกตัวให้ ``fake_llm``."""

    async def llm_client_with_fake_llm() -> AsyncGenerator[AsyncOpenAI]:
        async with httpx2.AsyncClient(transport=httpx2.MockTransport(fake_llm)) as http:
            yield create_client(http, base_url=FAKE_BASE_URL, api_key=FAKE_API_KEY, timeout_seconds=5)

    app = create_app(settings)
    app.dependency_overrides[get_llm_client] = llm_client_with_fake_llm
    with TestClient(app) as client:
        yield client


def completion(content: str | None) -> dict[str, object]:
    """body ของ chat completion แบบ OpenAI เท่าที่ SDK ต้องการ."""
    return {
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "created": 0,
        "model": "test-model",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
    }


def llm_replies_ok(request: httpx2.Request) -> httpx2.Response:
    return httpx2.Response(200, json=completion("llm-said-MARKER"))


def llm_replies_like_groq(request: httpx2.Request) -> httpx2.Response:
    # Groq ใช้ API แบบ OpenAI แต่ส่งค่าที่ type ของ OpenAI ไม่รู้จัก (service_tier="on_demand") + ฟิลด์ของตัวเอง (x_groq)
    # ต้องยังได้คำตอบ — เจอจริงตอนต่อ Groq ครั้งแรก: เปิด strict validation แล้วทุกแชตได้ 502
    return httpx2.Response(
        200, json={**completion("groq-said-hello"), "service_tier": "on_demand", "x_groq": {"id": "req_test"}}
    )


def llm_times_out(request: httpx2.Request) -> httpx2.Response:
    # MockTransport ไม่นับเวลาเอง (ไม่มี network) — จำลอง timeout ด้วยการ raise ชนิดเดียวกับที่ httpx2 raise จริง
    raise httpx2.ReadTimeout("LLM did not answer in time", request=request)


def llm_refuses_connection(request: httpx2.Request) -> httpx2.Response:
    raise httpx2.ConnectError("connection refused", request=request)


def llm_server_error(request: httpx2.Request) -> httpx2.Response:
    return httpx2.Response(500, json={"error": {"message": "internal"}})


def llm_rejects_api_key(request: httpx2.Request) -> httpx2.Response:
    return httpx2.Response(401, json={"error": {"message": "invalid api key"}})


def llm_replies_not_json(request: httpx2.Request) -> httpx2.Response:
    return httpx2.Response(200, text="this is not json")


def llm_replies_wrong_shape(request: httpx2.Request) -> httpx2.Response:
    return httpx2.Response(200, json={"answer": "llm-said-MARKER"})


def llm_replies_without_content(request: httpx2.Request) -> httpx2.Response:
    # เช่น โมเดล reasoning ใช้ token หมดระหว่าง "คิด" — ได้ 200 แต่ content เป็น null
    return httpx2.Response(200, json=completion(None))


def llm_replies_without_choices(request: httpx2.Request) -> httpx2.Response:
    return httpx2.Response(200, json={**completion("x"), "choices": []})


# --- ทางปกติ ---


def test_chat_returns_mock_reply(client: TestClient) -> None:
    response = client.post("/chat", json={"message": "สวัสดี"})

    assert response.status_code == 200
    assert response.json() == {"reply": "(mock) ได้รับข้อความ: สวัสดี"}


def test_message_is_trimmed_before_reaching_llm(client: TestClient) -> None:
    response = client.post("/chat", json={"message": "  สวัสดี \n"})

    assert response.json() == {"reply": "(mock) ได้รับข้อความ: สวัสดี"}


def test_reply_comes_from_llm_completion(settings: Settings) -> None:
    with client_with_fake_llm(settings, llm_replies_ok) as client:
        response = client.post("/chat", json={"message": "สวัสดี"})

    assert response.status_code == 200
    assert response.json() == {"reply": "llm-said-MARKER"}


def test_groq_specific_fields_do_not_break_the_reply(settings: Settings) -> None:
    with client_with_fake_llm(settings, llm_replies_like_groq) as client:
        response = client.post("/chat", json={"message": "สวัสดี"})

    assert response.status_code == 200
    assert response.json() == {"reply": "groq-said-hello"}


def test_request_to_llm_follows_openai_chat_format(settings: Settings) -> None:
    seen: list[httpx2.Request] = []

    def recording_llm(request: httpx2.Request) -> httpx2.Response:
        seen.append(request)
        return llm_replies_ok(request)

    with client_with_fake_llm(settings, recording_llm) as client:
        client.post("/chat", json={"message": "สวัสดี"})

    request = seen[0]
    assert request.method == "POST"
    assert str(request.url) == f"{FAKE_BASE_URL}/chat/completions"
    assert request.headers["authorization"] == f"Bearer {FAKE_API_KEY}"
    body = json.loads(request.content)
    assert body["model"] == settings.llm_model
    assert body["messages"] == [
        {"role": "system", "content": SYSTEM_PROMPT},
        {"role": "user", "content": "สวัสดี"},
    ]
    assert body["max_completion_tokens"] == MAX_COMPLETION_TOKENS
    assert body["reasoning_effort"] == REASONING_EFFORT
    assert "stream" not in body  # ยังไม่ stream (step ถัดไป)


def test_lifespan_gives_sdk_the_configured_url_and_api_key(settings: Settings) -> None:
    configured = settings.model_copy(
        update={"llm_base_url": "https://llm.example.com/openai/v1", "llm_api_key": SecretStr("configured-key")}
    )
    app = create_app(configured)

    with TestClient(app):
        llm = app.state.llm
        assert isinstance(llm, AsyncOpenAI)
        assert str(llm.base_url) == "https://llm.example.com/openai/v1/"
        assert llm.api_key == "configured-key"


def test_mock_mode_without_api_key_uses_placeholder_key(settings: Settings) -> None:
    app = create_app(settings)

    with TestClient(app):
        assert app.state.llm.api_key == MOCK_API_KEY


# --- request ที่ไม่ผ่าน validation (Pydantic) ---


@pytest.mark.parametrize(
    "body",
    [
        pytest.param({"message": ""}, id="empty"),
        pytest.param({"message": "   \n"}, id="whitespace-only"),
        pytest.param({}, id="missing-message"),
        pytest.param({"message": 123}, id="not-a-string"),
        pytest.param({"message": "สวัสดี", "role": "admin"}, id="unknown-field"),
    ],
)
def test_invalid_body_is_rejected(client: TestClient, body: dict[str, object]) -> None:
    assert client.post("/chat", json=body).status_code == 422


def test_too_long_message_is_rejected_without_echoing_it(client: TestClient) -> None:
    message = "secret-note " * (MAX_MESSAGE_CHARS // 10)  # ยาวเกินเพดานแน่นอน

    response = client.post("/chat", json={"message": message})

    assert response.status_code == 422
    # ข้อความแชตอาจมีข้อมูลผู้ป่วย — error ต้องบอกแค่ว่าผิดตรงไหน ไม่ส่งข้อความกลับ (ข้อ 20)
    assert "secret-note" not in response.text
    errors = response.json()["detail"]
    assert errors[0]["type"] == "string_too_long"
    assert all(set(error) == {"loc", "type", "msg"} for error in errors)


# --- LLM มีปัญหา (exception handling) ---


def test_llm_timeout_returns_504(settings: Settings) -> None:
    with client_with_fake_llm(settings, llm_times_out) as client:
        response = client.post("/chat", json={"message": "สวัสดี"})

    assert response.status_code == 504
    assert response.json() == {"detail": "chat provider timed out"}


@pytest.mark.parametrize(
    "fake_llm",
    [
        pytest.param(llm_refuses_connection, id="connection-refused"),
        pytest.param(llm_server_error, id="server-error"),
        pytest.param(llm_rejects_api_key, id="unauthorized"),
        pytest.param(llm_replies_not_json, id="not-json"),
        pytest.param(llm_replies_wrong_shape, id="wrong-shape"),
        pytest.param(llm_replies_without_content, id="null-content"),
        pytest.param(llm_replies_without_choices, id="no-choices"),
    ],
)
def test_llm_failure_returns_502(settings: Settings, fake_llm: FakeLlm) -> None:
    with client_with_fake_llm(settings, fake_llm) as client:
        response = client.post("/chat", json={"message": "สวัสดี"})

    assert response.status_code == 502
    assert response.json() == {"detail": "chat provider failed"}


# --- log และ repr ต้องไม่มีข้อความแชต (ข้อ 13, 20) ---


def test_chat_text_is_never_logged(settings: Settings, caplog: pytest.LogCaptureFixture) -> None:
    caplog.set_level(logging.DEBUG)

    with TestClient(create_app(settings)) as client:  # ทางสำเร็จ (mock ปกติ ผ่าน SDK จริง)
        client.post("/chat", json={"message": "user-typed-MARKER"})
    with client_with_fake_llm(settings, llm_replies_wrong_shape) as client:  # ทางล้ม: คำตอบผิดรูปที่มีข้อความของ LLM
        client.post("/chat", json={"message": "user-typed-MARKER"})

    assert "llm call ok" in caplog.text  # log metadata มีจริง
    assert "llm call returned no content" in caplog.text  # คำตอบผิดรูป (ไม่ strict) มาทางนี้ ไม่ใช่ทาง APIError
    assert "MARKER" not in caplog.text
    # lifespan กด logger ของ openai SDK ไว้ที่ INFO แม้ระดับ log ของแอปเป็น DEBUG
    assert not [r for r in caplog.records if r.name.startswith("openai") and r.levelno < logging.INFO]


def test_chat_models_hide_text_in_repr() -> None:
    assert "user-typed-MARKER" not in repr(ChatRequest(message="user-typed-MARKER"))
    assert "llm-said-MARKER" not in repr(ChatResponse(reply="llm-said-MARKER"))
