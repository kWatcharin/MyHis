import { useState } from 'react'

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
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field'
import { Textarea } from '@/components/ui/textarea'

// ตรงกับ cancel_reason varchar(500) ของ stock_receipt / stock_issue
const MAX_REASON_LENGTH = 500

interface CancelDocumentDialogProps {
  // หัวกล่อง เช่น "ยกเลิกใบรับ RC2570-0001" (null = ปิด)
  title: string | null
  // ผลของการยกเลิกเอกสารชนิดนั้น (แสดงใต้หัวกล่อง)
  description: string
  // id ของช่องเหตุผล — ไม่ซ้ำกันต่อชนิดเอกสาร
  inputId: string
  // ข้อความปุ่มยืนยัน เช่น "ยกเลิกใบรับ"
  confirmLabel: string
  // ตัวอย่างเหตุผลใต้ช่องกรอก
  reasonHint: string
  onOpenChange: (open: boolean) => void
  // throw Error(ข้อความไทย) เมื่อไม่สำเร็จ — แสดงในกล่องนี้
  onConfirm: (reason: string) => Promise<void>
}

// ยืนยันยกเลิกเอกสารคลังทั้งใบ (สิทธิ์ <doc>.delete) — ต้องมีเหตุผล ระบบลงรายการกลับยอด ใบเดิมยังอยู่ในรายการ
export function CancelDocumentDialog({
  title,
  description,
  inputId,
  confirmLabel,
  reasonHint,
  onOpenChange,
  onConfirm,
}: CancelDocumentDialogProps) {
  const [reason, setReason] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [isSaving, setIsSaving] = useState(false)

  const close = (open: boolean) => {
    if (open || isSaving) return
    setReason('')
    setError(null)
    onOpenChange(false)
  }

  const handleConfirm = async () => {
    const trimmed = reason.trim()
    if (trimmed === '') return
    setIsSaving(true)
    try {
      await onConfirm(trimmed)
      setReason('')
      setError(null)
      onOpenChange(false)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'เกิดข้อผิดพลาด ลองใหม่อีกครั้ง')
    } finally {
      setIsSaving(false)
    }
  }

  return (
    <AlertDialog open={title !== null} onOpenChange={close}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <AlertDialogDescription>{description}</AlertDialogDescription>
        </AlertDialogHeader>
        <Field data-invalid={error !== null}>
          <FieldLabel htmlFor={inputId}>เหตุผลที่ยกเลิก</FieldLabel>
          <Textarea
            id={inputId}
            rows={3}
            value={reason}
            maxLength={MAX_REASON_LENGTH}
            onChange={(e) => {
              setReason(e.target.value)
              setError(null)
            }}
            aria-invalid={error !== null}
          />
          <FieldDescription>{reasonHint}</FieldDescription>
          {error && <FieldError>{error}</FieldError>}
        </Field>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={isSaving}>ปิด</AlertDialogCancel>
          <AlertDialogAction
            variant="danger"
            // เหตุผลว่างกดไม่ได้ — backend ก็ปฏิเสธ (cancel reason is required)
            disabled={isSaving || reason.trim() === ''}
            onClick={() => void handleConfirm()}
          >
            {isSaving ? 'กำลังยกเลิก...' : confirmLabel}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
