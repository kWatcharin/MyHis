import { Sparkles } from 'lucide-react'
import { useEffect, useRef } from 'react'

import { formatThaiDateTime } from '@/lib/date'
import { cn } from '@/lib/utils'

import { SUGGESTED_PROMPTS, type ChatMessage } from './mockChat'

interface ChatMessageListProps {
  messages: ChatMessage[]
  isReplying: boolean
  onPickPrompt: (prompt: string) => void
}

function AssistantAvatar() {
  return (
    <span
      aria-hidden
      className="flex size-8 shrink-0 items-center justify-center rounded-full bg-primary/10 text-primary"
    >
      <Sparkles className="size-4" />
    </span>
  )
}

// บทสนทนา: ผู้ใช้ = bubble ชิดขวาสี primary, ผู้ช่วย = ข้อความชิดซ้ายพร้อม avatar
// เลื่อนลงล่างสุดเองเมื่อมีข้อความใหม่หรือเริ่มพิมพ์ตอบ
export function ChatMessageList({ messages, isReplying, onPickPrompt }: ChatMessageListProps) {
  const endRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    endRef.current?.scrollIntoView({ block: 'end' })
  }, [messages.length, isReplying])

  if (messages.length === 0 && !isReplying) {
    return (
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-6 overflow-y-auto px-4 py-8 text-center">
        <span className="flex size-12 items-center justify-center rounded-2xl bg-primary/10 text-primary">
          <Sparkles className="size-6" aria-hidden />
        </span>
        <div className="flex flex-col gap-1">
          <p className="text-lg font-semibold tracking-tight text-balance">มีอะไรให้ช่วยไหมคะ</p>
          <p className="text-sm text-pretty text-muted-foreground">
            พิมพ์คำถามด้านล่าง หรือเลือกตัวอย่างคำถาม
          </p>
        </div>
        <div className="grid w-full max-w-xl gap-2 sm:grid-cols-2">
          {SUGGESTED_PROMPTS.map((prompt) => (
            <button
              key={prompt}
              type="button"
              onClick={() => onPickPrompt(prompt)}
              className="rounded-xl border bg-card px-3 py-2.5 text-left text-sm transition-colors outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50"
            >
              {prompt}
            </button>
          ))}
        </div>
      </div>
    )
  }

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div
        role="log"
        aria-live="polite"
        aria-label="บทสนทนา"
        className="mx-auto flex w-full max-w-3xl flex-col gap-5 px-3 py-5 sm:px-6"
      >
        {messages.map((message) =>
          message.role === 'user' ? (
            <div key={message.id} className="flex justify-end">
              <p
                title={formatThaiDateTime(message.createdAt)}
                className="max-w-[85%] rounded-2xl rounded-br-md bg-primary px-3.5 py-2 text-sm whitespace-pre-wrap text-primary-foreground [overflow-wrap:anywhere] sm:max-w-[75%]"
              >
                {message.content}
              </p>
            </div>
          ) : (
            <div key={message.id} className="flex items-start gap-3">
              <AssistantAvatar />
              <p
                title={formatThaiDateTime(message.createdAt)}
                // ข้อความแจ้ง error (ส่งไม่สำเร็จ) ไม่ได้มาจาก AI — แสดงสีอันตรายให้แยกออกจากคำตอบ
                role={message.isError ? 'alert' : undefined}
                className={cn(
                  'min-w-0 flex-1 pt-1 text-sm leading-relaxed whitespace-pre-wrap [overflow-wrap:anywhere]',
                  message.isError && 'text-destructive',
                )}
              >
                {message.content}
              </p>
            </div>
          ),
        )}
        {isReplying && (
          <div className="flex items-center gap-3">
            <AssistantAvatar />
            <span className="flex items-center gap-1" role="status" aria-label="กำลังพิมพ์คำตอบ">
              {[0, 150, 300].map((delay) => (
                <span
                  key={delay}
                  className="size-1.5 animate-bounce rounded-full bg-muted-foreground/70 motion-reduce:animate-pulse"
                  style={{ animationDelay: `${delay}ms` }}
                />
              ))}
            </span>
          </div>
        )}
        <div ref={endRef} />
      </div>
    </div>
  )
}
