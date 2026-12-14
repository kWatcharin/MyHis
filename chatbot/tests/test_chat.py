"""เทสของ POST /chat — ยิงผ่านแอปจริง (create_app + lifespan) ตาม docs/python-guidelines.md ข้อ 17.

มี LLM ให้เทส 2 แบบ:
- fixture ``client``: ใช้ LLM ปลอมตัวจริงของแอป (chat/mock_llm.py) ที่ lifespan ต่อไว้ — เหมือนรัน dev server
- ``client_with_fake_llm``: สลับ httpx client ด้วย ``app.dependency_overrides`` ให้คุยกับ LLM ปลอมที่เทสเขียนเอง
  ใช้จำลองกรณีที่ mock ปกติทำไม่ได้ เช่น timeout, 500, คำตอบผิดรูป
"""

import logging
from collections.abc import AsyncGenerator, Callable, Generator
from contextlib import contextmanager

import httpx
import pytest
from fastapi.testclient import TestClient
from pydantic import SecretStr

from my_his_chatbot.chat.schemas import MAX_MESSAGE_CHARS, ChatRequest, ChatResponse
from my_his_chatbot.config import Settings
from my_his_chatbot.deps import get_http_client
from my_his_chatbot.main import create_app

# LLM ปลอมของแต่ละเทส: รับ request ที่ llm_client ส่งออก แล้วคืน response (หรือ raise) ตามกรณีที่อยากจำลอง
FakeLlm = Callable[[httpx.Request], httpx.Response]


@contextmanager
def client_with_fake_llm(settings: Settings, fake_llm: FakeLlm) -> Generator[TestClient]:
    """แอปจริงทั้งตัว ยกเว้น httpx client ที่ router ได้รับ — ถูกแทนด้วยตัวที่ส่ง request ทุกตัวให้ ``fake_llm``."""

    async def http_client_with_fake_llm() -> AsyncGenerator[httpx.AsyncClient]:
        async with httpx.AsyncClient(transport=httpx.MockTransport(fake_llm)) as http:
            yield http

    app = create_app(settings)
    app.dependency_overrides[get_http_client] = http_client_with_fake_llm
    with TestClient(app) as client:
        yield client


def llm_times_out(request: httpx.Request) -> httpx.Response:
    # MockTransport ไม่นับเวลาเอง (ไม่มี network) — จำลอง timeout ด้วยการ raise ชนิดเดียวกับที่ httpx raise จริง
    raise httpx.ReadTimeout("LLM did not answer in time", request=request)


def llm_refuses_connection(request: httpx.Request) -> httpx.Response:
    raise httpx.ConnectError("connection refused", request=request)


def llm_server_error(request: httpx.Request) -> httpx.Response:
    return httpx.Response(500, json={"error": "internal"})


def llm_replies_not_json(request: httpx.Request) -> httpx.Response:
    return httpx.Response(200, text="this is not json")


def llm_replies_wrong_shape(request: httpx.Request) -> httpx.Response:
    return httpx.Response(200, json={"answer": "llm-said-MARKER"})


# --- ทางปกติ ---


def test_chat_returns_mock_reply(client: TestClient) -> None:
    response = client.post("/chat", json={"message": "สวัสดี"})

    assert response.status_code == 200
    assert response.json() == {"reply": "(mock) ได้รับข้อความ: สวัสดี"}


def test_message_is_trimmed_before_reaching_llm(client: TestClient) -> None:
    response = client.post("/chat", json={"message": "  สวัสดี \n"})

    assert response.json() == {"reply": "(mock) ได้รับข้อความ: สวัสดี"}


def test_api_key_is_sent_to_llm_as_bearer_token(settings: Settings) -> None:
    seen: list[httpx.Request] = []

    def recording_llm(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(200, json={"reply": "ok"})

    with_key = settings.model_copy(update={"llm_api_key": SecretStr("test-llm-key")})
    with client_with_fake_llm(with_key, recording_llm) as client:
        client.post("/chat", json={"message": "สวัสดี"})

    assert seen[0].headers["authorization"] == "Bearer test-llm-key"


def test_no_authorization_header_without_api_key(settings: Settings) -> None:
    seen: list[httpx.Request] = []

    def recording_llm(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(200, json={"reply": "ok"})

    with client_with_fake_llm(settings, recording_llm) as client:
        client.post("/chat", json={"message": "สวัสดี"})

    assert "authorization" not in seen[0].headers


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
        pytest.param(llm_replies_not_json, id="not-json"),
        pytest.param(llm_replies_wrong_shape, id="wrong-shape"),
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

    with TestClient(create_app(settings)) as client:  # ทางสำเร็จ (mock ปกติ)
        client.post("/chat", json={"message": "user-typed-MARKER"})
    with client_with_fake_llm(settings, llm_replies_wrong_shape) as client:  # ทางล้ม: คำตอบผิดรูปที่มีข้อความของ LLM
        client.post("/chat", json={"message": "user-typed-MARKER"})

    assert "llm call ok" in caplog.text  # log metadata มีจริง
    assert "llm call failed" in caplog.text
    assert "MARKER" not in caplog.text


def test_chat_models_hide_text_in_repr() -> None:
    assert "user-typed-MARKER" not in repr(ChatRequest(message="user-typed-MARKER"))
    assert "llm-said-MARKER" not in repr(ChatResponse(reply="llm-said-MARKER"))
