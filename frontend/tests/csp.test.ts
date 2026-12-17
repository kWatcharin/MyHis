// test ล็อก Content-Security-Policy ของหน้าเว็บ (frontend/Caddyfile) — รันด้วย `bun test` ในโฟลเดอร์ frontend
//
// CSP คือด่านที่กันหน้าเว็บในเบราว์เซอร์ (ซึ่งมีข้อมูลผู้ป่วย) โหลดสคริปต์จากที่อื่นหรือส่งข้อมูลออกไปนอกระบบ จึงเทียบแบบตรงตัว
// ทุก directive: จะเพิ่มโดเมนภายนอกต้องแก้ทั้ง Caddyfile และรายการในไฟล์นี้อย่างตั้งใจ
import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'

const TURNSTILE = 'https://challenges.cloudflare.com'

const ALLOWED: Record<string, string[]> = {
  'default-src': ["'self'"],
  'script-src': ["'self'", TURNSTILE],
  'frame-src': [TURNSTILE],
  'style-src': ["'self'", "'unsafe-inline'"],
  'img-src': ["'self'", 'data:', 'blob:'],
  'font-src': ["'self'", 'data:'],
  'connect-src': ["'self'"],
  'object-src': ["'none'"],
  'base-uri': ["'self'"],
  'form-action': ["'self'"],
  'frame-ancestors': ["'none'"],
}

function policies(): string[] {
  const caddyfile = readFileSync(new URL('../Caddyfile', import.meta.url), 'utf8')
  return [...caddyfile.matchAll(/^\s*Content-Security-Policy\s+"([^"]*)"/gm)].map((match) => match[1])
}

// เบราว์เซอร์ใช้ directive ตัวแรกเมื่อชื่อซ้ำ — ซ้ำจึงถือว่าผิด ไม่ใช่เขียนทับกันเงียบ ๆ
function directives(policy: string): Record<string, string[]> {
  const result: Record<string, string[]> = {}
  for (const part of policy.split(';')) {
    const [name, ...sources] = part.trim().split(/\s+/)
    if (!name) continue
    if (name in result) throw new Error(`directive ซ้ำ: ${name}`)
    result[name] = sources
  }
  return result
}

describe('Content-Security-Policy ของ frontend/Caddyfile', () => {
  test('ประกาศไว้ที่เดียว', () => {
    expect(policies()).toHaveLength(1)
  })

  test('อนุญาตเท่าที่ระบุไว้เท่านั้น', () => {
    expect(directives(policies()[0])).toEqual(ALLOWED)
  })
})
