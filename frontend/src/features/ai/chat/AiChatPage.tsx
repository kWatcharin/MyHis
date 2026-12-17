import { PanelLeft, SquarePen } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useLocation } from 'react-router'

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { useAuth } from '@/features/auth/AuthContext'
import { findMenuPage } from '@/features/auth/menu'
import { ApiError } from '@/lib/api'

import { aiChatApi } from './aiChatApi'
import { ChatComposer } from './ChatComposer'
import { ChatMessageList } from './ChatMessageList'
import { ChatSessionList } from './ChatSessionList'
import {
  FAKE_REPLY_DELAY_MS,
  NEW_SESSION_TITLE,
  appendMessage,
  chatErrorMessage,
  createSession,
  fakeReply,
  makeErrorMessage,
  makeMessage,
  seedSessions,
  sortSessions,
  type ChatMessage,
  type ChatSession,
} from './mockChat'

// หน้าแชต AI (เมนู AI › Chat) — แชตที่สร้างจาก "แชตใหม่" ส่งไป AI จริง (aiChatApi) ส่วน session ตัวอย่างตอบปลอมในหน้าเว็บ
// ข้อมูลอยู่ใน memory หายเมื่อรีเฟรช (ยังไม่มีประวัติฝั่ง backend)
// ซ้าย = ประวัติแชต (มือถือ = sheet), ขวา = บทสนทนา, ล่าง = ช่องพิมพ์
// activeId = null คือ "แชตใหม่" ที่ยังไม่มีข้อความ — สร้าง session จริงตอนส่งข้อความแรก
// ความสูงเต็มจอหักแถบบน (h-12) กับ padding ของ <main> ใน AppShell (p-4 / md:p-6) แล้วเลื่อนเฉพาะในแต่ละแผง
export function AiChatPage() {
  const { menu } = useAuth()
  const { pathname } = useLocation()
  const pageTitle = findMenuPage(menu, pathname)?.label ?? 'Chat'

  const [sessions, setSessions] = useState<ChatSession[]>(() => seedSessions())
  const [activeId, setActiveId] = useState<string | null>(null)
  const [draft, setDraft] = useState('')
  // session ที่รอคำตอบอยู่ — รอได้ทีละข้อความทั้งหน้า (ระหว่างรอสลับไปดู session อื่นได้)
  const [replyingId, setReplyingId] = useState<string | null>(null)
  const [deleting, setDeleting] = useState<ChatSession | null>(null)
  const [isSessionSheetOpen, setIsSessionSheetOpen] = useState(false)
  const timers = useRef<number[]>([])

  useEffect(() => {
    const pending = timers.current
    return () => pending.forEach((timer) => window.clearTimeout(timer))
  }, [])

  const sortedSessions = useMemo(() => sortSessions(sessions), [sessions])
  const activeSession = sessions.find((session) => session.id === activeId) ?? null
  // แชตใหม่ที่ยังไม่มีข้อความ (activeSession = null) จะกลายเป็น session live ตอนส่งข้อความแรก
  const isLive = activeSession?.isLive ?? true

  const startNewChat = () => {
    setActiveId(null)
    setDraft('')
    setIsSessionSheetOpen(false)
  }

  const selectSession = (id: string) => {
    setActiveId(id)
    setIsSessionSheetOpen(false)
  }

  const finishReply = (id: string, reply: ChatMessage) => {
    // session อาจถูกลบระหว่างรอ — map แล้วไม่เจอก็ไม่เกิดอะไร
    setSessions((prev) => prev.map((s) => (s.id === id ? appendMessage(s, reply) : s)))
    setReplyingId((current) => (current === id ? null : current))
  }

  // คำตอบจาก AI จริง: ล้มเมื่อไรต่อข้อความแจ้ง error ในแชตแทน (ไม่ค้างสถานะ "กำลังพิมพ์…")
  const replyFromAi = async (id: string, content: string) => {
    try {
      const { reply } = await aiChatApi.send(content)
      finishReply(id, makeMessage('assistant', reply))
    } catch (err) {
      finishReply(id, makeErrorMessage(chatErrorMessage(err instanceof ApiError ? err.status : null)))
    }
  }

  const send = (text: string) => {
    const content = text.trim()
    if (!content || replyingId !== null) return

    const userMessage = makeMessage('user', content)
    let sessionId = activeId
    if (sessionId === null) {
      const session = appendMessage(createSession(), userMessage)
      sessionId = session.id
      setSessions((prev) => [session, ...prev])
      setActiveId(sessionId)
    } else {
      const id = sessionId
      setSessions((prev) => prev.map((s) => (s.id === id ? appendMessage(s, userMessage) : s)))
    }
    setDraft('')
    setReplyingId(sessionId)

    const id = sessionId
    if (isLive) {
      void replyFromAi(id, content)
      return
    }
    // session ตัวอย่าง: ตอบปลอมหลังหน่วงเวลาเหมือน mockup เดิม
    const timer = window.setTimeout(() => {
      timers.current = timers.current.filter((t) => t !== timer)
      finishReply(id, makeMessage('assistant', fakeReply(content)))
    }, FAKE_REPLY_DELAY_MS)
    timers.current.push(timer)
  }

  const confirmDelete = () => {
    if (!deleting) return
    const id = deleting.id
    setSessions((prev) => prev.filter((s) => s.id !== id))
    if (activeId === id) setActiveId(null)
    if (replyingId === id) setReplyingId(null)
    setDeleting(null)
  }

  const sessionList = (
    <ChatSessionList
      sessions={sortedSessions}
      activeId={activeId}
      onSelect={selectSession}
      onNew={startNewChat}
      onDelete={(session) => {
        setIsSessionSheetOpen(false)
        setDeleting(session)
      }}
    />
  )

  return (
    <div className="flex h-[calc(100dvh-5rem)] flex-col md:h-[calc(100dvh-6rem)]">
      <h1 className="sr-only">{pageTitle}</h1>
      <Card className="min-h-0 flex-1 flex-row gap-0 py-0">
        <aside aria-label="ประวัติแชต" className="hidden w-64 shrink-0 flex-col border-r bg-muted/40 md:flex">
          {sessionList}
        </aside>

        <section aria-label="บทสนทนา" className="flex min-w-0 flex-1 flex-col">
          <header className="flex h-12 shrink-0 items-center gap-2 border-b px-2 sm:px-3">
            <Button
              variant="ghost"
              size="icon-sm"
              className="md:hidden"
              aria-label="เปิดประวัติแชต"
              onClick={() => setIsSessionSheetOpen(true)}
            >
              <PanelLeft />
            </Button>
            <h2 className="min-w-0 truncate text-sm font-semibold">
              {activeSession?.title ?? NEW_SESSION_TITLE}
            </h2>
            {isLive ? (
              <Badge variant="info" className="shrink-0">
                Groq
              </Badge>
            ) : (
              <Badge variant="warning" className="shrink-0">
                Mockup
              </Badge>
            )}
            <Button
              variant="ghost"
              size="icon-sm"
              className="ml-auto md:hidden"
              aria-label="แชตใหม่"
              onClick={startNewChat}
            >
              <SquarePen />
            </Button>
          </header>

          {/* key ต่อ session: สลับแชตแล้วเริ่มกล่องเลื่อนใหม่ (เลื่อนลงล่างสุดเสมอ แม้จำนวนข้อความเท่ากัน) */}
          <ChatMessageList
            key={activeId ?? 'new'}
            messages={activeSession?.messages ?? []}
            isReplying={replyingId !== null && replyingId === activeId}
            onPickPrompt={send}
          />

          <ChatComposer
            value={draft}
            onChange={setDraft}
            onSend={() => send(draft)}
            isReplying={replyingId !== null}
            isLive={isLive}
          />
        </section>
      </Card>

      {/* มือถือ: ประวัติแชตเป็น sheet ด้านซ้าย เลือกแล้วปิดเอง */}
      <Sheet open={isSessionSheetOpen} onOpenChange={setIsSessionSheetOpen}>
        <SheetContent side="left" className="w-72 gap-0 p-0">
          <SheetHeader className="border-b">
            <SheetTitle>ประวัติแชต</SheetTitle>
            <SheetDescription className="sr-only">เลือกแชตที่ต้องการดู หรือเริ่มแชตใหม่</SheetDescription>
          </SheetHeader>
          {sessionList}
        </SheetContent>
      </Sheet>

      <AlertDialog open={deleting !== null} onOpenChange={(open) => !open && setDeleting(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>ลบแชตนี้?</AlertDialogTitle>
            <AlertDialogDescription>
              "{deleting?.title}" จะถูกลบออกจากประวัติแชต (ประวัติแชตอยู่ในหน้านี้เท่านั้น ไม่ได้เก็บที่เซิร์ฟเวอร์)
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>ยกเลิก</AlertDialogCancel>
            <AlertDialogAction variant="danger" onClick={confirmDelete}>
              ลบแชต
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  )
}
