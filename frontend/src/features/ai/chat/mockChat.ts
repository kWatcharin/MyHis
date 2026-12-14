// ข้อมูลและตรรกะของหน้าแชต AI แบบ mockup — ยังไม่ต่อ API (ตอบปลอมในหน้าเว็บ เก็บใน memory หายเมื่อรีเฟรช)
// ตั้งใจไม่เก็บลง localStorage: ต่อไปข้อความแชตอาจมีข้อมูลผู้ป่วย ห้ามค้างในเบราว์เซอร์
// ข้อมูลตัวอย่างเป็นคำถามทั่วไป ไม่มีชื่อ/HN ผู้ป่วย และไม่มีผลคำนวณทางคลินิก
// ข้อความแสดงเป็นตัวอักษรล้วน (whitespace-pre-wrap) ยังไม่แปล markdown
//
// ฟังก์ชันในไฟล์นี้เป็นฟังก์ชันล้วน (คืน object ใหม่ ไม่แก้ของเดิม) ทดสอบได้ใน tests/mockChat.test.ts

export type ChatRole = 'user' | 'assistant'

export interface ChatMessage {
  id: string
  role: ChatRole
  content: string
  // ISO timestamp (UTC) — แสดงเป็นเวลาไทยด้วย formatThaiDateTime
  createdAt: string
}

export interface ChatSession {
  id: string
  title: string
  messages: ChatMessage[]
  updatedAt: string
}

// เพดานความยาวข้อความ ให้ตรงกับ MAX_MESSAGE_CHARS ของ chatbot (chatbot/src/my_his_chatbot/chat/schemas.py)
export const MAX_MESSAGE_CHARS = 2000

// ชื่อ session ใหม่ = ข้อความแรกที่ตัดเหลือไม่เกินนี้ (นับตัวอักษร)
export const TITLE_MAX_CHARS = 30

export const NEW_SESSION_TITLE = 'แชตใหม่'

// ปุ่มคำถามตัวอย่างตอน session ยังว่าง
export const SUGGESTED_PROMPTS = [
  'สรุปขั้นตอนการส่งเวรแบบ SBAR',
  'ช่วยร่างข้อความแจ้งนัดตรวจแล็ปให้คนไข้',
  'เช็กลิสต์เตรียมของก่อนเจาะเลือด',
  'วิธีจัดลำดับงานช่วงเวรดึก',
]

// หน่วงก่อนบอทตอบ ให้เห็นสถานะ "กำลังพิมพ์…"
export const FAKE_REPLY_DELAY_MS = 800

let counter = 0

export function newId(): string {
  counter += 1
  return `mock-${Date.now().toString(36)}-${counter}`
}

// ข้อความแรก → ชื่อ session: ยุบช่องว่าง ตัดตามจำนวนตัวอักษร (Array.from กันตัดกลางอักขระคู่ เช่น emoji)
export function titleFrom(text: string): string {
  const flat = text.replace(/\s+/g, ' ').trim()
  const chars = Array.from(flat)
  if (chars.length === 0) return NEW_SESSION_TITLE
  return chars.length > TITLE_MAX_CHARS ? `${chars.slice(0, TITLE_MAX_CHARS).join('').trimEnd()}…` : flat
}

export function createSession(now: Date = new Date()): ChatSession {
  return { id: newId(), title: NEW_SESSION_TITLE, messages: [], updatedAt: now.toISOString() }
}

export function makeMessage(role: ChatRole, content: string, now: Date = new Date()): ChatMessage {
  return { id: newId(), role, content, createdAt: now.toISOString() }
}

// ต่อข้อความท้าย session — ข้อความแรกของผู้ใช้ใน session ที่ยังไม่มีชื่อ ตั้งเป็นชื่อ session
export function appendMessage(session: ChatSession, message: ChatMessage): ChatSession {
  const isFirstUserMessage =
    message.role === 'user' && !session.messages.some((m) => m.role === 'user')
  return {
    ...session,
    title:
      isFirstUserMessage && session.title === NEW_SESSION_TITLE
        ? titleFrom(message.content)
        : session.title,
    messages: [...session.messages, message],
    updatedAt: message.createdAt,
  }
}

// session ที่เพิ่งคุยล่าสุดอยู่บน
export function sortSessions(sessions: ChatSession[]): ChatSession[] {
  return [...sessions].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))
}

// คำตอบปลอม — ไม่วิเคราะห์ข้อความจริง แค่บอกว่ายังไม่ต่อ AI
export function fakeReply(text: string): string {
  const preview = titleFrom(text)
  return [
    `ได้รับข้อความ "${preview}" แล้วค่ะ`,
    'ตอนนี้หน้านี้เป็นตัวอย่างหน้าจอ ยังไม่ได้เชื่อมต่อ AI จริง คำตอบนี้จึงเป็นข้อความตัวอย่าง',
    'เมื่อเชื่อมต่อแล้ว คำตอบจะมาจากผู้ช่วย AI ของระบบ',
  ].join('\n\n')
}

// session ตัวอย่างตอนเปิดหน้า (เวลาย้อนหลังจาก now)
export function seedSessions(now: Date = new Date()): ChatSession[] {
  const at = (minutesAgo: number) => new Date(now.getTime() - minutesAgo * 60_000)
  const conversation = (
    title: string,
    minutesAgo: number,
    turns: [string, string][],
  ): ChatSession => {
    const messages = turns.flatMap(([question, answer], index) => [
      makeMessage('user', question, at(minutesAgo + (turns.length - index) * 2 + 1)),
      makeMessage('assistant', answer, at(minutesAgo + (turns.length - index) * 2)),
    ])
    return { id: newId(), title, messages, updatedAt: at(minutesAgo).toISOString() }
  }

  return [
    conversation('สรุปขั้นตอนส่งเวรแบบ SBAR', 15, [
      [
        'สรุปขั้นตอนการส่งเวรแบบ SBAR ให้หน่อย',
        [
          'SBAR แบ่งการส่งเวรเป็น 4 ส่วน:',
          '• S – Situation: ตอนนี้เกิดอะไรขึ้น',
          '• B – Background: ประวัติและข้อมูลที่เกี่ยวข้อง',
          '• A – Assessment: การประเมินของเรา',
          '• R – Recommendation: สิ่งที่ต้องทำต่อ',
          '',
          '(ข้อความตัวอย่าง — ยังไม่ได้เชื่อมต่อ AI)',
        ].join('\n'),
      ],
    ]),
    conversation('เช็กลิสต์เตรียมของก่อนเจาะเลือด', 60 * 26, [
      [
        'เช็กลิสต์เตรียมของก่อนเจาะเลือดมีอะไรบ้าง',
        'ตัวอย่างคำตอบ: ตรวจใบสั่งแล็ป หลอดเลือดให้ตรงชนิดการตรวจ สายรัด สำลีแอลกอฮอล์ เข็ม/ชุดเจาะ ป้ายชื่อหลอด และภาชนะทิ้งของมีคม\n\n(ข้อความตัวอย่าง — ยังไม่ได้เชื่อมต่อ AI)',
      ],
      [
        'ต้องติดป้ายหลอดตอนไหน',
        'ตัวอย่างคำตอบ: ติดป้ายข้างตัวคนไข้หลังเจาะทันที และยืนยันตัวตนคนไข้ก่อนเสมอ\n\n(ข้อความตัวอย่าง — ยังไม่ได้เชื่อมต่อ AI)',
      ],
    ]),
    conversation('จัดลำดับงานช่วงเวรดึก', 60 * 24 * 3, [
      [
        'ช่วยแนะนำวิธีจัดลำดับงานช่วงเวรดึก',
        'ตัวอย่างคำตอบ: เริ่มจากงานที่มีเวลากำหนดตายตัว แล้วไล่ตามความเร่งด่วน เผื่อเวลาให้เหตุไม่คาดคิด และจดสิ่งที่ต้องส่งต่อเวรเช้าระหว่างทาง\n\n(ข้อความตัวอย่าง — ยังไม่ได้เชื่อมต่อ AI)',
      ],
    ]),
  ]
}
