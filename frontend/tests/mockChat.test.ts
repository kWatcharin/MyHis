// ตรรกะล้วนของหน้าแชต AI (src/features/ai/chat/mockChat.ts) — รันด้วย `bun test` ในโฟลเดอร์ frontend
import { describe, expect, test } from 'bun:test'

import {
  NEW_SESSION_TITLE,
  TITLE_MAX_CHARS,
  appendMessage,
  chatErrorMessage,
  createSession,
  makeErrorMessage,
  makeMessage,
  seedSessions,
  sortSessions,
  titleFrom,
} from '../src/features/ai/chat/mockChat'

describe('titleFrom', () => {
  test('keeps a short message and collapses whitespace', () => {
    expect(titleFrom('  สรุป   ขั้นตอน\nส่งเวร  ')).toBe('สรุป ขั้นตอน ส่งเวร')
  })

  test('cuts a long message to TITLE_MAX_CHARS characters plus an ellipsis', () => {
    const title = titleFrom('ก'.repeat(TITLE_MAX_CHARS + 10))
    expect(Array.from(title)).toHaveLength(TITLE_MAX_CHARS + 1)
    expect(title.endsWith('…')).toBe(true)
  })

  test('falls back to the new-chat title for blank text', () => {
    expect(titleFrom('   ')).toBe(NEW_SESSION_TITLE)
  })
})

describe('appendMessage', () => {
  test('names a new session after its first user message', () => {
    const session = appendMessage(createSession(), makeMessage('user', 'เช็กลิสต์ก่อนเจาะเลือด'))
    expect(session.title).toBe('เช็กลิสต์ก่อนเจาะเลือด')
    expect(session.messages).toHaveLength(1)
  })

  test('keeps the title on later messages and moves updatedAt', () => {
    const later = new Date('2026-12-14T10:00:00Z')
    const first = appendMessage(createSession(), makeMessage('user', 'คำถามแรก'))
    const second = appendMessage(first, makeMessage('user', 'คำถามที่สอง', later))
    expect(second.title).toBe('คำถามแรก')
    expect(second.updatedAt).toBe(later.toISOString())
  })

  test('does not change the original session', () => {
    const original = createSession()
    appendMessage(original, makeMessage('user', 'สวัสดี'))
    expect(original.messages).toHaveLength(0)
    expect(original.title).toBe(NEW_SESSION_TITLE)
  })
})

test('sortSessions puts the most recent session first', () => {
  const sessions = seedSessions(new Date('2026-12-14T10:00:00Z'))
  const sorted = sortSessions([...sessions].reverse())
  expect(sorted.map((s) => s.id)).toEqual(sessions.map((s) => s.id))
})

test('seed messages are in time order inside each session', () => {
  for (const session of seedSessions()) {
    const times = session.messages.map((m) => m.createdAt)
    expect(times).toEqual([...times].sort())
    expect(session.messages.every((m, i) => m.role === (i % 2 === 0 ? 'user' : 'assistant'))).toBe(true)
  }
})

describe('live sessions', () => {
  test('a session from "new chat" talks to the real AI', () => {
    expect(createSession().isLive).toBe(true)
  })

  test('seeded example sessions stay mock', () => {
    expect(seedSessions().every((s) => !s.isLive)).toBe(true)
  })

  test('appendMessage keeps the live flag', () => {
    expect(appendMessage(createSession(), makeMessage('user', 'สวัสดี')).isLive).toBe(true)
  })
})

describe('chatErrorMessage', () => {
  test('maps each backend status to its own Thai message', () => {
    const statuses = [400, 401, 403, 408, 503]
    const messages = statuses.map(chatErrorMessage)
    expect(new Set(messages).size).toBe(statuses.length)
    expect(chatErrorMessage(503)).toContain('ไม่พร้อมใช้งาน')
    expect(chatErrorMessage(400)).toContain('2,000')
  })

  test('unknown status and no response fall back to a generic retry message', () => {
    expect(chatErrorMessage(null)).toBe(chatErrorMessage(500))
    expect(chatErrorMessage(null)).toContain('ลองส่งใหม่')
  })
})

test('makeErrorMessage is an assistant message flagged as an error', () => {
  const message = makeErrorMessage('ส่งไม่สำเร็จ')
  expect(message.role).toBe('assistant')
  expect(message.isError).toBe(true)
  expect(makeMessage('assistant', 'ok').isError).toBeUndefined()
})
