import { ArrowUp, TriangleAlert } from 'lucide-react'
import { useRef, type FormEvent, type KeyboardEvent } from 'react'

import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { cn } from '@/lib/utils'

import { MAX_MESSAGE_CHARS } from './mockChat'

interface ChatComposerProps {
  value: string
  onChange: (value: string) => void
  onSend: () => void
  // กำลังรอคำตอบ — พิมพ์ต่อได้แต่ส่งไม่ได้
  isReplying: boolean
  // true = ข้อความออกไป AI ภายนอกจริง → เตือนเรื่องข้อมูลผู้ป่วย
  isLive: boolean
}

// ช่องพิมพ์ด้านล่าง: Enter = ส่ง, Shift+Enter = ขึ้นบรรทัดใหม่ (ระหว่างเลือกคำด้วย IME ไม่ส่ง)
// ช่องสูงตามเนื้อหา (field-sizing ของ Textarea) ถึงเพดานแล้วเลื่อนในช่อง
export function ChatComposer({ value, onChange, onSend, isReplying, isLive }: ChatComposerProps) {
  const textareaRef = useRef<HTMLTextAreaElement>(null)
  const length = Array.from(value).length
  const isTooLong = length > MAX_MESSAGE_CHARS
  const canSend = value.trim().length > 0 && !isTooLong && !isReplying

  const submit = () => {
    if (!canSend) return
    onSend()
    textareaRef.current?.focus()
  }

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault()
    submit()
  }

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault()
      submit()
    }
  }

  return (
    <form onSubmit={handleSubmit} className="mx-auto flex w-full max-w-3xl flex-col gap-1.5 px-3 pb-3 sm:px-6">
      <div
        className={cn(
          'flex items-end gap-2 rounded-2xl border bg-background p-2 shadow-xs transition-colors',
          'focus-within:border-ring focus-within:ring-3 focus-within:ring-ring/50',
          isTooLong && 'border-destructive focus-within:border-destructive focus-within:ring-destructive/20',
        )}
      >
        <Textarea
          ref={textareaRef}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          onKeyDown={handleKeyDown}
          placeholder="พิมพ์ข้อความ…"
          aria-label="ข้อความถึงผู้ช่วย AI"
          aria-invalid={isTooLong || undefined}
          rows={1}
          className="max-h-40 min-h-9 resize-none overflow-y-auto border-0 bg-transparent px-1.5 py-1.5 shadow-none focus-visible:border-0 focus-visible:ring-0 dark:bg-transparent"
        />
        <Button
          type="submit"
          size="icon"
          disabled={!canSend}
          aria-label="ส่งข้อความ"
          className="shrink-0 rounded-full"
        >
          <ArrowUp />
        </Button>
      </div>
      <div className="flex items-center justify-between gap-3 px-1 text-xs text-muted-foreground">
        {isLive ? (
          // ยังไม่มีตัวคัดกรองข้อมูลผู้ป่วยก่อนส่งออก (backend/src/ai_chat/service.rs) — คำเตือนนี้คือด่านเดียวตอนนี้
          <span className="flex items-start gap-1 text-warning-ink">
            <TriangleAlert className="mt-px size-3.5 shrink-0" aria-hidden />
            ข้อความถูกส่งไปผู้ให้บริการ AI ภายนอก ห้ามพิมพ์ชื่อ, HN หรือข้อมูลที่ระบุตัวผู้ป่วย
          </span>
        ) : (
          <span>แชตตัวอย่าง — ตอบด้วยข้อความตัวอย่าง ไม่ได้เชื่อมต่อ AI</span>
        )}
        <span className={cn('tabular-nums', isTooLong && 'font-medium text-destructive')}>
          {length.toLocaleString('th-TH')}/{MAX_MESSAGE_CHARS.toLocaleString('th-TH')}
        </span>
      </div>
    </form>
  )
}
