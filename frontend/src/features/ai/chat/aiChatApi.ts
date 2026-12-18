import { api } from '@/lib/api'

// ตรงกับ ChatResponse ของ backend (backend/src/ai_chat/dto.rs)
export interface ChatReply {
  reply: string
}

export const aiChatApi = {
  // ส่งทีละข้อความ (ยังไม่ส่งประวัติบทสนทนา — AI จึงจำข้อความก่อนหน้าไม่ได้)
  // backend ตรวจสิทธิ์ ai_chat.view แล้วส่งต่อ chatbot → LLM ภายนอก (Groq): 400 ข้อความว่าง/ยาวเกิน, 503 ไม่พร้อมใช้งาน
  send: (message: string) => api.post<ChatReply>('/ai/chat', { message }),
}
