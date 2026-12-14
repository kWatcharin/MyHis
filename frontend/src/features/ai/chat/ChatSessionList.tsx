import { EllipsisVertical, MessageSquare, SquarePen, Trash2 } from 'lucide-react'

import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { formatThaiDateTime } from '@/lib/date'
import { cn } from '@/lib/utils'

import type { ChatSession } from './mockChat'

interface ChatSessionListProps {
  sessions: ChatSession[]
  activeId: string | null
  onSelect: (id: string) => void
  onNew: () => void
  onDelete: (session: ChatSession) => void
}

// แผงรายการ session (ซ้ายบนจอกว้าง / ใน sheet บนมือถือ): ปุ่มแชตใหม่ + รายการเรียงล่าสุดก่อน
export function ChatSessionList({ sessions, activeId, onSelect, onNew, onDelete }: ChatSessionListProps) {
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2">
      <div className="px-2 pt-2">
        <Button variant="outline" className="w-full justify-start" onClick={onNew}>
          <SquarePen />
          แชตใหม่
        </Button>
      </div>
      <p className="px-4 pt-1 text-xs font-medium text-muted-foreground">ประวัติแชต</p>
      <nav aria-label="ประวัติแชต" className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        {sessions.length === 0 ? (
          <p className="px-2 py-6 text-center text-sm text-muted-foreground">ยังไม่มีแชต</p>
        ) : (
          <ul className="flex flex-col gap-0.5">
            {sessions.map((session) => {
              const isActive = session.id === activeId
              return (
                <li key={session.id} className="group/session relative">
                  <button
                    type="button"
                    onClick={() => onSelect(session.id)}
                    aria-current={isActive ? 'page' : undefined}
                    className={cn(
                      'flex w-full items-start gap-2 rounded-lg py-2 pr-9 pl-2 text-left text-sm transition-colors outline-none',
                      'hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50',
                      isActive && 'bg-accent text-accent-foreground hover:bg-accent',
                    )}
                  >
                    <MessageSquare className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
                    <span className="flex min-w-0 flex-col">
                      <span className="truncate font-medium">{session.title}</span>
                      <span className="truncate text-xs text-muted-foreground">
                        {formatThaiDateTime(session.updatedAt)}
                      </span>
                    </span>
                  </button>
                  <DropdownMenu>
                    <DropdownMenuTrigger
                      render={
                        <Button
                          variant="ghost"
                          size="icon-xs"
                          aria-label={`ตัวเลือกของแชต ${session.title}`}
                          // จอสัมผัสไม่มี hover จึงแสดงตลอด — จอกว้างโผล่เมื่อชี้/โฟกัส/เปิดเมนูอยู่
                          className="absolute top-2 right-1.5 md:opacity-0 md:group-hover/session:opacity-100 md:focus-visible:opacity-100 md:aria-expanded:opacity-100"
                        />
                      }
                    >
                      <EllipsisVertical />
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end">
                      <DropdownMenuItem variant="destructive" onClick={() => onDelete(session)}>
                        <Trash2 />
                        ลบแชต
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                </li>
              )
            })}
          </ul>
        )}
      </nav>
    </div>
  )
}
