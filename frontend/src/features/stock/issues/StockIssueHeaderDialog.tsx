import { useEffect } from 'react'
import { Controller, useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import * as z from 'zod'

import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'

import type { IssueHeaderInput, StockIssue } from '../stockApi'

// ตรงกับความยาวคอลัมน์ใน migration stock_issues
const MAX_DESTINATION_LENGTH = 200
const MAX_REF_NO_LENGTH = 50
const MAX_NOTE_LENGTH = 500

const headerSchema = z.object({
  destination: z
    .string()
    .trim()
    .min(1, 'กรอกปลายทาง/เหตุผลการเบิก')
    .max(MAX_DESTINATION_LENGTH, `ยาวได้ไม่เกิน ${MAX_DESTINATION_LENGTH} ตัวอักษร`),
  refNo: z.string().max(MAX_REF_NO_LENGTH, `ยาวได้ไม่เกิน ${MAX_REF_NO_LENGTH} ตัวอักษร`),
  note: z.string().max(MAX_NOTE_LENGTH, `ยาวได้ไม่เกิน ${MAX_NOTE_LENGTH} ตัวอักษร`),
})

type HeaderFormValues = z.infer<typeof headerSchema>

const blankToNull = (value: string) => (value.trim() === '' ? null : value.trim())

interface StockIssueHeaderDialogProps {
  // ใบที่กำลังแก้ (null = ปิด)
  issue: StockIssue | null
  // ปลายทางที่เคยกรอก (เสนอในช่อง — พิมพ์ค่าใหม่ได้)
  destinations: string[]
  onOpenChange: (open: boolean) => void
  onSubmit: (input: IssueHeaderInput) => Promise<void>
}

// แก้ข้อความหัวใบเบิก (ปลายทาง / เลขที่อ้างอิง / หมายเหตุ) — บรรทัด/วันที่แก้ไม่ได้ (ผิด = ยกเลิกแล้วทำใหม่)
export function StockIssueHeaderDialog({
  issue,
  destinations,
  onOpenChange,
  onSubmit,
}: StockIssueHeaderDialogProps) {
  const form = useForm<HeaderFormValues>({
    resolver: zodResolver(headerSchema),
    defaultValues: { destination: '', refNo: '', note: '' },
  })

  useEffect(() => {
    if (!issue) return
    form.reset({ destination: issue.destination, refNo: issue.refNo ?? '', note: issue.note ?? '' })
  }, [issue, form])

  const handleSubmit = form.handleSubmit(async (values) => {
    try {
      await onSubmit({
        destination: values.destination,
        refNo: blankToNull(values.refNo),
        note: blankToNull(values.note),
      })
      onOpenChange(false)
    } catch (err) {
      form.setError('root', {
        message: err instanceof Error ? err.message : 'เกิดข้อผิดพลาด ลองใหม่อีกครั้ง',
      })
    }
  })

  return (
    <Dialog open={issue !== null} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>แก้ไขใบเบิก {issue?.docNo}</DialogTitle>
          <DialogDescription>
            แก้ได้เฉพาะข้อความหัวใบ ถ้ารายการ/จำนวน/วันที่/ผู้ป่วยผิด ให้ยกเลิกใบนี้แล้วเบิกใหม่
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={handleSubmit}>
          <FieldGroup>
            <Controller
              name="destination"
              control={form.control}
              render={({ field, fieldState }) => (
                <Field data-invalid={fieldState.invalid}>
                  <FieldLabel htmlFor="issue-header-destination">ปลายทาง / เหตุผลการเบิก</FieldLabel>
                  <Input
                    {...field}
                    id="issue-header-destination"
                    list="issue-header-destination-options"
                    maxLength={MAX_DESTINATION_LENGTH}
                    aria-invalid={fieldState.invalid}
                  />
                  <datalist id="issue-header-destination-options">
                    {destinations.map((destination) => (
                      <option key={destination} value={destination} />
                    ))}
                  </datalist>
                  <FieldDescription>อย่าใส่ชื่อ/HN ผู้ป่วย (ผูกผู้ป่วยที่บรรทัดตอนเบิก)</FieldDescription>
                  {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                </Field>
              )}
            />
            <Controller
              name="refNo"
              control={form.control}
              render={({ field, fieldState }) => (
                <Field data-invalid={fieldState.invalid}>
                  <FieldLabel htmlFor="issue-header-refNo">เลขที่เอกสารอ้างอิง</FieldLabel>
                  <Input {...field} id="issue-header-refNo" maxLength={MAX_REF_NO_LENGTH} aria-invalid={fieldState.invalid} />
                  {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                </Field>
              )}
            />
            <Controller
              name="note"
              control={form.control}
              render={({ field, fieldState }) => (
                <Field data-invalid={fieldState.invalid}>
                  <FieldLabel htmlFor="issue-header-note">หมายเหตุ</FieldLabel>
                  <Textarea
                    {...field}
                    id="issue-header-note"
                    rows={3}
                    maxLength={MAX_NOTE_LENGTH}
                    aria-invalid={fieldState.invalid}
                  />
                  {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                </Field>
              )}
            />
            {form.formState.errors.root && (
              <Field data-invalid>
                <FieldError>{form.formState.errors.root.message}</FieldError>
              </Field>
            )}
          </FieldGroup>
          <DialogFooter className="mt-4">
            <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
              ยกเลิก
            </Button>
            <Button type="submit" disabled={form.formState.isSubmitting}>
              {form.formState.isSubmitting ? 'กำลังบันทึก...' : 'บันทึก'}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
