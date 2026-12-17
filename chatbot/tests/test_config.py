from pathlib import Path

import pytest
from fastapi.testclient import TestClient
from pydantic import ValidationError

from my_his_chatbot.config import Settings
from my_his_chatbot.main import create_app

ENV_EXAMPLE = Path(__file__).resolve().parent.parent / ".env.example"


def test_settings_read_chatbot_prefixed_env(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    monkeypatch.setenv("CHATBOT_WORKERS", "3")
    monkeypatch.setenv("CHATBOT_LOG_LEVEL", "debug")

    loaded = Settings(_env_file=None)

    assert loaded.workers == 3
    assert loaded.log_level == "debug"


def test_settings_ignore_unprefixed_database_url(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    # DATABASE_URL ของ backend ต้องไม่ถูกหยิบมาใช้โดยบังเอิญ
    monkeypatch.setenv("DATABASE_URL", "postgres://backend:secret@db:5432/my_his")

    assert Settings(_env_file=None).database_url is None


def test_empty_database_url_means_not_configured(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    monkeypatch.setenv("CHATBOT_DATABASE_URL", "")

    assert Settings(_env_file=None).database_url is None


def test_settings_reject_invalid_worker_count(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    monkeypatch.setenv("CHATBOT_WORKERS", "0")

    with pytest.raises(ValidationError):
        Settings(_env_file=None)


def test_database_password_does_not_leak_through_repr(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    monkeypatch.setenv("CHATBOT_DATABASE_URL", "postgres://chatbot:topsecret@db:5432/my_his")

    loaded = Settings(_env_file=None)

    assert "topsecret" not in repr(loaded)
    assert "topsecret" not in str(loaded)


def test_llm_defaults_to_mock_without_api_key(settings: Settings) -> None:
    # ค่าปริยายต้องไม่ออกเน็ตและไม่ต้องมีความลับใด ๆ — clone มารันได้ทันที
    assert settings.llm_mode == "mock"
    assert settings.llm_api_key is None
    assert settings.llm_model == "openai/gpt-oss-120b"


def test_real_llm_mode_requires_api_key(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    monkeypatch.setenv("CHATBOT_LLM_MODE", "http")
    monkeypatch.setenv("CHATBOT_LLM_BASE_URL", "https://llm.example.com/v1")

    # ล้มตั้งแต่ตอนอ่าน config (ตอนแอปเริ่ม) ไม่ใช่ตอน request แรก — ข้อ 15
    with pytest.raises(ValidationError, match="CHATBOT_LLM_API_KEY"):
        Settings(_env_file=None)


def test_real_llm_mode_requires_base_url(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    # ลืมตั้ง URL = ค่าปริยาย .invalid ที่ต่อไม่ติด → ทุกแชตจะได้ 502 ตอนรัน ต้องล้มตั้งแต่ตอนเริ่มแทน
    monkeypatch.setenv("CHATBOT_LLM_MODE", "http")
    monkeypatch.setenv("CHATBOT_LLM_API_KEY", "test-key-from-env")

    with pytest.raises(ValidationError, match="CHATBOT_LLM_BASE_URL"):
        Settings(_env_file=None)


@pytest.mark.parametrize(
    "base_url",
    [
        pytest.param("https://api.groq.com", id="host-only"),
        pytest.param("https://api.groq.com/openai", id="missing-version"),
        pytest.param("https://api.groq.com/openai/v1/chat/completions", id="full-endpoint"),
    ],
)
def test_real_llm_mode_rejects_base_url_without_api_version(
    monkeypatch: pytest.MonkeyPatch, settings: Settings, base_url: str
) -> None:
    # SDK ต่อ /chat/completions ท้าย base URL เอง — ค่าแบบนี้ได้ 404 ทุกแชต ต้องล้มตั้งแต่ตอนเริ่มแทน (ข้อ 15)
    monkeypatch.setenv("CHATBOT_LLM_MODE", "http")
    monkeypatch.setenv("CHATBOT_LLM_BASE_URL", base_url)
    monkeypatch.setenv("CHATBOT_LLM_API_KEY", "test-key-from-env")

    with pytest.raises(ValidationError, match="CHATBOT_LLM_BASE_URL must end with the API version path"):
        Settings(_env_file=None)


def test_real_llm_mode_accepts_url_and_api_key_from_env(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    monkeypatch.setenv("CHATBOT_LLM_MODE", "http")
    monkeypatch.setenv("CHATBOT_LLM_BASE_URL", "https://api.groq.com/openai/v1/")
    monkeypatch.setenv("CHATBOT_LLM_API_KEY", "test-key-from-env")
    monkeypatch.setenv("CHATBOT_LLM_MODEL", "some/other-model")

    loaded = Settings(_env_file=None)

    assert loaded.llm_base_url == "https://api.groq.com/openai/v1/"
    assert loaded.llm_model == "some/other-model"
    assert loaded.llm_api_key is not None
    assert loaded.llm_api_key.get_secret_value() == "test-key-from-env"


def test_llm_api_key_does_not_leak_through_repr(monkeypatch: pytest.MonkeyPatch, settings: Settings) -> None:
    monkeypatch.setenv("CHATBOT_LLM_API_KEY", "topsecret-llm-key")

    loaded = Settings(_env_file=None)

    assert "topsecret-llm-key" not in repr(loaded)
    assert "topsecret-llm-key" not in str(loaded)


def test_env_example_is_a_valid_mock_config(settings: Settings) -> None:
    # .env.example คือไฟล์ที่คนใหม่คัดลอกเป็น .env — ต้องโหลดผ่าน และได้โหมด mock ที่ไม่ต้องมีความลับ
    loaded = Settings(_env_file=ENV_EXAMPLE)

    assert loaded.llm_mode == "mock"
    assert loaded.llm_base_url == "http://mock-llm.invalid"
    assert loaded.llm_api_key is None


def test_app_starts_without_database_pool(settings: Settings) -> None:
    app = create_app(settings)

    with TestClient(app):
        assert app.state.db is None
