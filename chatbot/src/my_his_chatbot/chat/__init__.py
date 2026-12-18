"""ฟีเจอร์แชต: POST /chat — ลำดับการเรียก router → service → llm_client (→ mock_llm ในโหมด mock)."""

from my_his_chatbot.chat.llm_client import MOCK_API_KEY, LlmError, LlmTimeout, create_client
from my_his_chatbot.chat.mock_llm import transport as mock_llm_transport
from my_his_chatbot.chat.router import router

__all__ = ["MOCK_API_KEY", "LlmError", "LlmTimeout", "create_client", "mock_llm_transport", "router"]
