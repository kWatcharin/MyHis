import { useEffect, useMemo, useRef, useState } from 'react'
import { Controller, useFieldArray, useForm, useWatch } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { Plus, X } from 'lucide-react'
import * as z from 'zod'

import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Combobox,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
} from '@/components/ui/combobox'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Textarea } from '@/components/ui/textarea'
import { ThaiDateInput } from '@/components/ui/thai-date-input'
import { PatientCombobox } from '@/features/patients/PatientCombobox'
import type { Patient } from '@/features/patients/patientsApi'
import { formatThaiDate, todayIso } from '@/lib/date'
import { textIncludes } from '@/lib/search'
import { cn } from '@/lib/utils'

import type {
  IssueInput,
  IssueItemOption,
  IssueOptions,
  IssuePreviewLine,
  ReceiptBudgetYearOption,
  ReceiptUnitOption,
} from '../stockApi'
import { stockApi } from '../stockApi'
import { IssueSaveError } from './issueErrors'
import { formatCount, formatIssueLots, quantityFormula } from './issueFormat'

// ตรงกับ backend/src/stock/service/issues.rs และความยาวคอลัมน์ใน migration stock_issues
const MAX_LINES = 100
const MAX_BASE_QUANTITY = 10_000_000
const MAX_DESTINATION_LENGTH = 200
const MAX_REF_NO_LENGTH = 50
const MAX_NOTE_LENGTH = 500
// หน่วงพรีวิวระหว่างพิมพ์ (ยิงเมื่อหยุดพิมพ์)
const PREVIEW_DELAY_MS = 300

// หน่วยที่เลือกได้ของรายการ: หน่วยฐาน (1 หน่วย = 1 หน่วยฐาน) + หน่วยแปลง
function itemUnits(item: IssueItemOption): ReceiptUnitOption[] {
  return [{ id: item.baseUnitId, name: item.baseUnitName, factor: 1 }, ...item.conversions]
}

// ช่องตัวเลขเก็บเป็นสตริงในฟอร์ม ('' = ว่าง) แล้วแปลงตอนส่ง (เหมือนฟอร์มใบรับ)
function positiveWholeNumber(value: string): number | null {
  const trimmed = value.trim()
  return /^\d+$/.test(trimmed) && Number(trimmed) > 0 ? Number(trimmed) : null
}

// ปีงบที่ครอบวันที่ (ตัวเลือกเรียงปีล่าสุดก่อน — ช่วงวันทับกันได้ จึงเลือกปีแรกที่ครอบ แก้เองได้ในฟอร์ม)
function yearContaining(years: ReceiptBudgetYearOption[], date: string) {
  return years.find((year) => year.startDate <= date && date <= year.endDate)
}

const isIsoDate = (value: string) => /^\d{4}-\d{2}-\d{2}$/.test(value)

const lineSchema = z.object({
  itemId: z.string(),
  unitId: z.string(),
  quantity: z.string(),
  // uuid ผู้ป่วย ('' = ไม่ผูก) — มีผลเฉพาะรายการที่ผูกผู้ป่วยได้
  patientId: z.string(),
})

// ผู้ป่วยของบรรทัดที่จะส่งจริง ('' = ไม่ผูก): รายการต้องผูกได้ และผู้ใช้ต้องเห็นช่องผู้ป่วย (มี patient.view)
function effectivePatient(item: IssueItemOption, patientId: string, canLinkPatients: boolean): string {
  return item.patientLinkable && canLinkPatients ? patientId : ''
}

// กฎของบรรทัดขึ้นกับรายการ (มาจาก options) — backend ตรวจซ้ำทุกข้อ ยกเว้นของพอไหมที่ดูจากพรีวิว
function buildSchema(options: IssueOptions | null, today: string, canLinkPatients: boolean) {
  const items = new Map((options?.items ?? []).map((item) => [item.id, item]))
  return z
    .object({
      budgetYearId: z.string().min(1, 'เลือกปีงบประมาณ'),
      issuedOn: z.string().min(1, 'กรอกวันที่เบิก'),
      destination: z
        .string()
        .trim()
        .min(1, 'กรอกปลายทาง/เหตุผลการเบิก')
        .max(MAX_DESTINATION_LENGTH, `ยาวได้ไม่เกิน ${MAX_DESTINATION_LENGTH} ตัวอักษร`),
      refNo: z.string().max(MAX_REF_NO_LENGTH, `ยาวได้ไม่เกิน ${MAX_REF_NO_LENGTH} ตัวอักษร`),
      note: z.string().max(MAX_NOTE_LENGTH, `ยาวได้ไม่เกิน ${MAX_NOTE_LENGTH} ตัวอักษร`),
      lines: z
        .array(lineSchema)
        .min(1, 'เพิ่มรายการอย่างน้อย 1 บรรทัด')
        .max(MAX_LINES, `ใบเบิกหนึ่งใบมีได้ไม่เกิน ${MAX_LINES} บรรทัด`),
    })
    .superRefine((v, ctx) => {
      const issue = (path: (string | number)[], message: string) =>
        ctx.addIssue({ code: 'custom', path, message })
      if (v.issuedOn && v.issuedOn > today) issue(['issuedOn'], 'วันที่เบิกต้องไม่เกินวันนี้')
      const year = options?.budgetYears.find((b) => b.id === v.budgetYearId)
      if (year && v.issuedOn && (v.issuedOn < year.startDate || v.issuedOn > year.endDate)) {
        issue(['issuedOn'], 'วันที่เบิกไม่อยู่ในช่วงของปีงบประมาณที่เลือก')
      }

      v.lines.forEach((line, index) => {
        const item = items.get(line.itemId)
        if (!item) {
          issue(['lines', index, 'itemId'], 'เลือกรายการ')
          return
        }
        const unit = itemUnits(item).find((u) => u.id === line.unitId)
        if (!unit) issue(['lines', index, 'unitId'], 'เลือกหน่วย')
        const quantity = positiveWholeNumber(line.quantity)
        if (quantity === null) {
          issue(['lines', index, 'quantity'], 'จำนวนเต็มมากกว่า 0')
        } else if (unit && quantity * unit.factor > MAX_BASE_QUANTITY) {
          issue(
            ['lines', index, 'quantity'],
            `ไม่เกิน ${MAX_BASE_QUANTITY.toLocaleString('th-TH')} ${item.baseUnitName} ต่อบรรทัด`,
          )
        }
        // รายการเดียวกัน + ผู้ป่วยเดียวกัน (รวมไม่ผูกด้วยกัน) ซ้ำในใบไม่ได้ — backend: duplicate item for the same patient
        const patient = effectivePatient(item, line.patientId, canLinkPatients)
        const duplicate = v.lines.slice(0, index).some((earlier) => {
          const earlierItem = items.get(earlier.itemId)
          return (
            earlier.itemId === line.itemId &&
            earlierItem !== undefined &&
            effectivePatient(earlierItem, earlier.patientId, canLinkPatients) === patient
          )
        })
        if (duplicate) {
          issue(
            ['lines', index, patient || (item.patientLinkable && canLinkPatients) ? 'patientId' : 'itemId'],
            patient
              ? 'รายการเดียวกันของผู้ป่วยคนนี้ซ้ำกับบรรทัดก่อนหน้า รวมเป็นบรรทัดเดียว'
              : 'รายการซ้ำกับบรรทัดก่อนหน้า รวมเป็นบรรทัดเดียว (หรือผูกคนละผู้ป่วย)',
          )
        }
      })
    })
}

type IssueFormValues = z.infer<ReturnType<typeof buildSchema>>
type LineValues = IssueFormValues['lines'][number]

const EMPTY_LINE: LineValues = { itemId: '', unitId: '', quantity: '', patientId: '' }

function emptyValues(options: IssueOptions | null, today: string): IssueFormValues {
  return {
    budgetYearId: yearContaining(options?.budgetYears ?? [], today)?.id ?? '',
    issuedOn: today,
    destination: '',
    refNo: '',
    note: '',
    lines: [EMPTY_LINE],
  }
}

function blankToNull(value: string): string | null {
  const trimmed = value.trim()
  return trimmed === '' ? null : trimmed
}

function toInput(v: IssueFormValues, items: IssueItemOption[], canLinkPatients: boolean): IssueInput {
  return {
    budgetYearId: v.budgetYearId,
    issuedOn: v.issuedOn,
    destination: v.destination.trim(),
    refNo: blankToNull(v.refNo),
    note: blankToNull(v.note),
    lines: v.lines.map((line) => {
      const item = items.find((i) => i.id === line.itemId)
      const patient = item ? effectivePatient(item, line.patientId, canLinkPatients) : ''
      return {
        itemId: line.itemId,
        unitId: line.unitId,
        quantity: Number(line.quantity),
        // รายการที่ผูกไม่ได้ไม่ส่ง — backend ปฏิเสธ (item cannot be linked to a patient)
        patientId: patient === '' ? null : patient,
      }
    }),
  }
}

// คำขอพรีวิว: เฉพาะบรรทัดที่กรอกครบ (รายการ + หน่วย + จำนวนในเพดาน) พร้อม id ของแถวไว้แมปผลกลับ (ผลเรียงตามลำดับที่ส่ง)
// ไม่มี patientId — DTO พรีวิวไม่รับช่องที่ไม่รู้จัก
interface PreviewRequest {
  issuedOn: string
  rows: { rowId: string; itemId: string; unitId: string; quantity: number }[]
  // เพิ่มเมื่อต้องการพรีวิวใหม่ทั้งที่ข้อมูลเท่าเดิม (หลังได้ 409 ของไม่พอ)
  refresh: number
}

interface PreviewResult {
  key: string
  byRow: Record<string, IssuePreviewLine>
  failed: boolean
}

interface StockIssueFormDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  // ตัวเลือกรายการ/ปีงบ/ปลายทาง (null = ยังโหลดไม่เสร็จ)
  options: IssueOptions | null
  // ผู้ใช้มี patient.view — ไม่มี = ไม่แสดงช่องผู้ป่วยเลย (บันทึกแบบไม่ผูก)
  canLinkPatients: boolean
  // ทะเบียนผู้ป่วยสำหรับช่องเลือก (null = กำลังโหลด/โหลดไม่สำเร็จ)
  patients: Patient[] | null
  patientsFailed: boolean
  // throw IssueSaveError (ข้อความไทย + ข้อมูลของไม่พอ) เมื่อไม่สำเร็จ
  onSubmit: (input: IssueInput) => Promise<void>
}

// ฟอร์มเบิกของ: หัวใบ + บรรทัด (รายการ, หน่วย, จำนวน, ผู้ป่วยถ้ารายการผูกได้) พร้อมพรีวิวล็อตที่จะถูกตัด (FEFO) ใต้แต่ละบรรทัด
// พรีวิวเรียก backend ด้วยทั้งใบ (รายการเดียวกันหลายบรรทัดหักต่อกันตามลำดับ) — บันทึกได้เมื่อทุกบรรทัดพอและพรีวิวเป็นปัจจุบัน
export function StockIssueFormDialog({
  open,
  onOpenChange,
  options,
  canLinkPatients,
  patients,
  patientsFailed,
  onSubmit,
}: StockIssueFormDialogProps) {
  const today = todayIso()
  const schema = useMemo(() => buildSchema(options, today, canLinkPatients), [options, today, canLinkPatients])
  const form = useForm<IssueFormValues>({
    resolver: zodResolver(schema),
    defaultValues: emptyValues(null, today),
  })
  const lineRows = useFieldArray({ control: form.control, name: 'lines' })
  const [preview, setPreview] = useState<PreviewResult | null>(null)
  const [refresh, setRefresh] = useState(0)
  // รายการที่ backend ตอบว่าของไม่พอตอนบันทึก (เบิกตัดหน้า) — ไฮไลต์ทุกบรรทัดของรายการนี้จนกว่าจะแก้บรรทัด
  const [shortItemId, setShortItemId] = useState<string | null>(null)
  const requestSeq = useRef(0)

  useEffect(() => {
    if (!open || !options) return
    form.reset(emptyValues(options, today))
  }, [open, options, today, form])

  const [issuedOn, budgetYearId, lines] = useWatch({
    control: form.control,
    name: ['issuedOn', 'budgetYearId', 'lines'],
  })
  const items = useMemo(() => options?.items ?? [], [options])
  const budgetYears = options?.budgetYears ?? []
  const findItem = (id: string) => items.find((item) => item.id === id)
  const selectedYear = budgetYears.find((year) => year.id === budgetYearId)

  // บรรทัดที่ครบพอจะพรีวิว — คีย์เป็นสตริงเพื่อให้ effect ยิงใหม่เฉพาะเมื่อข้อมูลที่มีผลต่อ FEFO เปลี่ยน (ไม่รวมผู้ป่วย)
  const previewRequest: PreviewRequest = {
    issuedOn,
    rows: lineRows.fields.flatMap((row, index) => {
      const line = lines[index]
      const item = line ? items.find((i) => i.id === line.itemId) : undefined
      const unit = item ? itemUnits(item).find((u) => u.id === line?.unitId) : undefined
      const quantity = line ? positiveWholeNumber(line.quantity) : null
      if (!item || !unit || quantity === null || quantity * unit.factor > MAX_BASE_QUANTITY) return []
      return [{ rowId: row.id, itemId: item.id, unitId: unit.id, quantity }]
    }),
    refresh,
  }
  const dateOk = isIsoDate(issuedOn) && issuedOn <= today
  const previewable = dateOk && previewRequest.rows.length > 0
  const previewKey = previewable ? JSON.stringify(previewRequest) : ''

  useEffect(() => {
    if (!open || previewKey === '') return
    const request = JSON.parse(previewKey) as PreviewRequest
    const seq = ++requestSeq.current
    const timer = setTimeout(() => {
      stockApi
        .previewIssue({
          issuedOn: request.issuedOn,
          lines: request.rows.map(({ itemId, unitId, quantity }) => ({ itemId, unitId, quantity })),
        })
        .then((results) => {
          // ผลที่มาช้ากว่าคำขอล่าสุดทิ้ง — ห้ามทับผลที่ใหม่กว่า
          if (seq !== requestSeq.current) return
          const byRow: Record<string, IssuePreviewLine> = {}
          request.rows.forEach((row, index) => {
            const result = results[index]
            if (result) byRow[row.rowId] = result
          })
          setPreview({ key: previewKey, byRow, failed: false })
        })
        .catch(() => {
          if (seq !== requestSeq.current) return
          setPreview({ key: previewKey, byRow: {}, failed: true })
        })
    }, PREVIEW_DELAY_MS)
    return () => clearTimeout(timer)
  }, [open, previewKey])

  const previewFresh = preview !== null && preview.key === previewKey && !preview.failed
  // นับจากแถวของ field array — ค่าจาก useWatch อาจยังค้างจำนวนบรรทัดของรอบก่อนหลัง reset (เปิดฟอร์มครั้งที่สอง)
  const allLinesComplete = previewRequest.rows.length === lineRows.fields.length
  const shortCount = previewFresh
    ? Object.values(preview.byRow).filter((result) => result.status === 'short').length
    : 0
  const canSave = dateOk && allLinesComplete && previewFresh && shortCount === 0

  const revalidate = { shouldDirty: true, shouldValidate: form.formState.isSubmitted }

  const handleItemChange = (index: number, item: IssueItemOption | null) => {
    form.setValue(`lines.${index}.unitId`, item?.baseUnitId ?? '', revalidate)
    // ผู้ป่วยที่ติดมาจากบรรทัดก่อนเก็บไว้เฉพาะรายการที่ผูกได้
    if (!item?.patientLinkable) form.setValue(`lines.${index}.patientId`, '', revalidate)
    setShortItemId(null)
  }

  const addLine = () => {
    // บรรทัดใหม่ตั้งต้นด้วยผู้ป่วยของบรรทัดก่อน (ล้างเองถ้าเลือกรายการที่ผูกไม่ได้)
    const current = form.getValues('lines')
    const previous = current[current.length - 1]
    lineRows.append({ ...EMPTY_LINE, patientId: previous?.patientId ?? '' })
  }

  const close = (next: boolean) => {
    if (!next) setShortItemId(null)
    onOpenChange(next)
  }

  const handleSubmit = form.handleSubmit(async (values) => {
    try {
      await onSubmit(toInput(values, items, canLinkPatients))
      close(false)
    } catch (err) {
      if (err instanceof IssueSaveError && err.shortage) {
        // เบิกตัดหน้า: พรีวิวใหม่ (ยอดเปลี่ยนแล้ว) และไฮไลต์บรรทัดของรายการนั้น
        setShortItemId(err.shortage.itemId)
        setRefresh((n) => n + 1)
      }
      form.setError('root', {
        message: err instanceof Error ? err.message : 'เกิดข้อผิดพลาด ลองใหม่อีกครั้ง',
      })
    }
  })

  const saveHint = !dateOk
    ? 'กรอกวันที่เบิก (ไม่เกินวันนี้)'
    : !allLinesComplete
      ? 'กรอกรายการ หน่วย และจำนวนให้ครบทุกบรรทัด'
      : !previewFresh
        ? preview?.key === previewKey && preview.failed
          ? 'พรีวิวล็อตไม่สำเร็จ แก้บรรทัดหรือปิดแล้วเปิดฟอร์มใหม่'
          : 'กำลังคำนวณล็อตที่จะตัด...'
        : shortCount > 0
          ? `ของไม่พอ ${shortCount} บรรทัด แก้จำนวนก่อนบันทึก`
          : null

  return (
    <Dialog open={open} onOpenChange={close}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>เบิกของออกจากคลัง</DialogTitle>
        </DialogHeader>
        {options === null ? (
          <p className="py-6 text-sm text-muted-foreground">กำลังโหลดตัวเลือก...</p>
        ) : (
          <form onSubmit={handleSubmit}>
            <FieldGroup>
              <div className="grid grid-cols-1 items-start gap-4 sm:grid-cols-2">
                <Controller
                  name="issuedOn"
                  control={form.control}
                  render={({ field, fieldState }) => (
                    <Field data-invalid={fieldState.invalid}>
                      <FieldLabel htmlFor="issue-issuedOn">วันที่เบิก</FieldLabel>
                      <ThaiDateInput
                        id="issue-issuedOn"
                        value={field.value}
                        onChange={(value) => {
                          field.onChange(value)
                          // เติมปีงบจากวันที่ เมื่อปีที่เลือกอยู่ไม่ครอบวันนั้น
                          const current = budgetYears.find((y) => y.id === form.getValues('budgetYearId'))
                          if (value && !(current && current.startDate <= value && value <= current.endDate)) {
                            form.setValue('budgetYearId', yearContaining(budgetYears, value)?.id ?? '', revalidate)
                          }
                        }}
                        onBlur={field.onBlur}
                        max={today}
                        aria-invalid={fieldState.invalid}
                      />
                      <FieldDescription>เบิกย้อนหลังได้ (ล็อตที่หมดอายุก่อนวันที่เบิกจะไม่ถูกตัด)</FieldDescription>
                      {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                    </Field>
                  )}
                />
                <Controller
                  name="budgetYearId"
                  control={form.control}
                  render={({ field, fieldState }) => (
                    <Field data-invalid={fieldState.invalid}>
                      <FieldLabel htmlFor="issue-budgetYearId">ปีงบประมาณ</FieldLabel>
                      <NativeSelect {...field} id="issue-budgetYearId" aria-invalid={fieldState.invalid}>
                        <option value="">— เลือก —</option>
                        {budgetYears.map((year) => (
                          <option key={year.id} value={year.id}>
                            {year.year}
                          </option>
                        ))}
                      </NativeSelect>
                      <FieldDescription>
                        {budgetYears.length === 0
                          ? 'ยังไม่มีปีงบประมาณที่ใช้งานอยู่ เพิ่มได้ที่ การตั้งค่า > ตั้งค่าปีงบประมาณ'
                          : selectedYear
                            ? `${formatThaiDate(selectedYear.startDate)} – ${formatThaiDate(selectedYear.endDate)} · เลขที่ใบรันต่อปีงบ`
                            : 'เลขที่ใบรันต่อปีงบ'}
                      </FieldDescription>
                      {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                    </Field>
                  )}
                />
              </div>

              <div className="grid grid-cols-1 items-start gap-4 sm:grid-cols-2">
                <Controller
                  name="destination"
                  control={form.control}
                  render={({ field, fieldState }) => (
                    <Field data-invalid={fieldState.invalid}>
                      <FieldLabel htmlFor="issue-destination">ปลายทาง / เหตุผลการเบิก</FieldLabel>
                      <Input
                        {...field}
                        id="issue-destination"
                        list="issue-destination-options"
                        maxLength={MAX_DESTINATION_LENGTH}
                        placeholder="เช่น หอผู้ป่วยใน, ใช้ในคลินิก"
                        aria-invalid={fieldState.invalid}
                      />
                      <datalist id="issue-destination-options">
                        {options.destinations.map((destination) => (
                          <option key={destination} value={destination} />
                        ))}
                      </datalist>
                      <FieldDescription>อย่าใส่ชื่อ/HN ผู้ป่วย (ผูกผู้ป่วยที่บรรทัดแทน)</FieldDescription>
                      {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                    </Field>
                  )}
                />
                <Controller
                  name="refNo"
                  control={form.control}
                  render={({ field, fieldState }) => (
                    <Field data-invalid={fieldState.invalid}>
                      <FieldLabel htmlFor="issue-refNo">เลขที่เอกสารอ้างอิง</FieldLabel>
                      <Input
                        {...field}
                        id="issue-refNo"
                        maxLength={MAX_REF_NO_LENGTH}
                        placeholder="เช่น เลขที่ใบขอเบิก"
                        aria-invalid={fieldState.invalid}
                      />
                      {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                    </Field>
                  )}
                />
              </div>

              <Controller
                name="note"
                control={form.control}
                render={({ field, fieldState }) => (
                  <Field data-invalid={fieldState.invalid}>
                    <FieldLabel htmlFor="issue-note">หมายเหตุ</FieldLabel>
                    <Textarea
                      {...field}
                      id="issue-note"
                      rows={2}
                      maxLength={MAX_NOTE_LENGTH}
                      aria-invalid={fieldState.invalid}
                    />
                    <FieldDescription>อย่าใส่ชื่อ/HN ผู้ป่วย</FieldDescription>
                    {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                  </Field>
                )}
              />

              <Field data-invalid={Boolean(form.formState.errors.lines?.root ?? form.formState.errors.lines?.message)}>
                <FieldLabel>รายการที่เบิก</FieldLabel>
                <FieldDescription>
                  เลือกได้เฉพาะรายการที่ยังมีของ ระบบตัดล็อตที่หมดอายุก่อนให้เอง ดูล็อตที่จะถูกตัดได้ใต้แต่ละบรรทัด
                  {items.length === 0 && ' (ตอนนี้ไม่มีรายการไหนมีของในคลัง)'}
                </FieldDescription>
                {lineRows.fields.map((row, index) => {
                  const line = lines[index]
                  const item = line ? findItem(line.itemId) : undefined
                  const unit = item ? itemUnits(item).find((u) => u.id === line?.unitId) : undefined
                  const quantity = line ? positiveWholeNumber(line.quantity) : null
                  const complete = previewRequest.rows.some((r) => r.rowId === row.id)
                  // ผลพรีวิวล่าสุดของแถวนี้ (อาจเก่ากว่าที่พิมพ์อยู่ — แสดงจางระหว่างรอผลใหม่)
                  const result = complete && previewable ? preview?.byRow[row.id] : undefined
                  const stale = !previewFresh
                  const highlighted = shortItemId !== null && line?.itemId === shortItemId
                  const showPatient = Boolean(item?.patientLinkable) && canLinkPatients
                  return (
                    <div
                      key={row.id}
                      className={cn(
                        'flex flex-col gap-3 rounded-lg border p-3',
                        highlighted && 'border-danger bg-danger/5',
                      )}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-sm font-medium">บรรทัดที่ {index + 1}</span>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          aria-label={`เอาบรรทัดที่ ${index + 1} ออก`}
                          disabled={lineRows.fields.length === 1}
                          onClick={() => {
                            lineRows.remove(index)
                            setShortItemId(null)
                          }}
                        >
                          <X />
                        </Button>
                      </div>

                      <Controller
                        name={`lines.${index}.itemId`}
                        control={form.control}
                        render={({ field, fieldState }) => (
                          <Field data-invalid={fieldState.invalid}>
                            <FieldLabel htmlFor={`issue-line-${index}-item`}>รายการ</FieldLabel>
                            <Combobox
                              items={items}
                              value={findItem(field.value) ?? null}
                              onValueChange={(next) => {
                                field.onChange(next?.id ?? '')
                                handleItemChange(index, next)
                              }}
                              itemToStringLabel={(option) => option.name}
                              isItemEqualToValue={(a, b) => a.id === b.id}
                              filter={(option, query) =>
                                textIncludes(option.name, query) || textIncludes(option.categoryName, query)
                              }
                            >
                              <ComboboxInput
                                id={`issue-line-${index}-item`}
                                placeholder="พิมพ์เพื่อค้นหารายการ"
                                aria-invalid={fieldState.invalid}
                              />
                              <ComboboxContent>
                                <ComboboxEmpty>ไม่พบรายการที่ค้นหา (เฉพาะรายการที่ยังมีของ)</ComboboxEmpty>
                                <ComboboxList>
                                  {(option: IssueItemOption) => (
                                    <ComboboxItem key={option.id} value={option}>
                                      <span>
                                        {option.name}
                                        <span className="text-muted-foreground">
                                          {' '}
                                          · คงเหลือ {formatCount(option.onHand)} {option.baseUnitName}
                                        </span>
                                      </span>
                                      {!option.isActive && <Badge variant="outline">ปิดใช้งาน</Badge>}
                                    </ComboboxItem>
                                  )}
                                </ComboboxList>
                              </ComboboxContent>
                            </Combobox>
                            {item && (
                              <FieldDescription>
                                {item.categoryName} · คงเหลือ {formatCount(item.onHand)} {item.baseUnitName}
                                {item.trackExpiry && ' (รวมล็อตที่หมดอายุแล้ว ยอดที่เบิกได้ดูจากพรีวิว)'}
                                {!item.isActive && ' · รายการนี้ปิดใช้งานแล้ว (ยังเบิกของที่เหลือได้)'}
                              </FieldDescription>
                            )}
                            {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                          </Field>
                        )}
                      />

                      <div className="grid grid-cols-2 items-start gap-3">
                        <Controller
                          name={`lines.${index}.unitId`}
                          control={form.control}
                          render={({ field, fieldState }) => (
                            <Field data-invalid={fieldState.invalid}>
                              <FieldLabel htmlFor={`issue-line-${index}-unit`}>หน่วย</FieldLabel>
                              <NativeSelect
                                {...field}
                                onChange={(e) => {
                                  field.onChange(e)
                                  setShortItemId(null)
                                }}
                                id={`issue-line-${index}-unit`}
                                disabled={!item}
                                aria-invalid={fieldState.invalid}
                              >
                                {!item && <option value="">— เลือกรายการก่อน —</option>}
                                {item &&
                                  itemUnits(item).map((option) => (
                                    <option key={option.id} value={option.id}>
                                      {option.factor === 1
                                        ? `${option.name} (หน่วยฐาน)`
                                        : `${option.name} (= ${formatCount(option.factor)} ${item.baseUnitName})`}
                                    </option>
                                  ))}
                              </NativeSelect>
                              {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                            </Field>
                          )}
                        />
                        <Controller
                          name={`lines.${index}.quantity`}
                          control={form.control}
                          render={({ field, fieldState }) => (
                            <Field data-invalid={fieldState.invalid}>
                              <FieldLabel htmlFor={`issue-line-${index}-quantity`}>จำนวน</FieldLabel>
                              <Input
                                {...field}
                                onChange={(e) => {
                                  field.onChange(e)
                                  setShortItemId(null)
                                }}
                                id={`issue-line-${index}-quantity`}
                                type="number"
                                inputMode="numeric"
                                min={1}
                                aria-invalid={fieldState.invalid}
                              />
                              {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                            </Field>
                          )}
                        />
                      </div>

                      {showPatient && (
                        <Controller
                          name={`lines.${index}.patientId`}
                          control={form.control}
                          render={({ field, fieldState }) => (
                            <Field data-invalid={fieldState.invalid}>
                              <FieldLabel htmlFor={`issue-line-${index}-patient`}>ผู้ป่วย (ไม่บังคับ)</FieldLabel>
                              {patients !== null ? (
                                <PatientCombobox
                                  id={`issue-line-${index}-patient`}
                                  patients={patients}
                                  value={field.value === '' ? null : field.value}
                                  onChange={(id) => field.onChange(id ?? '')}
                                  invalid={fieldState.invalid}
                                />
                              ) : (
                                <FieldDescription>
                                  {patientsFailed
                                    ? 'โหลดรายชื่อผู้ป่วยไม่สำเร็จ บันทึกแบบไม่ผูกผู้ป่วยได้ หรือปิดแล้วเปิดฟอร์มใหม่'
                                    : 'กำลังโหลดรายชื่อผู้ป่วย...'}
                                </FieldDescription>
                              )}
                              {fieldState.invalid && <FieldError errors={[fieldState.error]} />}
                            </Field>
                          )}
                        />
                      )}

                      {item && unit && quantity !== null && (
                        <p className="text-sm text-muted-foreground">
                          {quantityFormula(quantity, unit.name, unit.factor, item.baseUnitName)}
                        </p>
                      )}
                      {item && result && (
                        <p
                          className={cn(
                            'text-sm',
                            result.status === 'short' ? 'font-medium text-danger-ink' : 'text-foreground',
                            stale && 'opacity-50',
                          )}
                          aria-live="polite"
                        >
                          {result.status === 'ok'
                            ? `ตัดจาก: ${formatIssueLots(result.lots, item.baseUnitName)}`
                            : `ไม่พอ (เบิกได้ ${formatCount(result.available)} ${item.baseUnitName})`}
                        </p>
                      )}
                    </div>
                  )
                })}
                {form.formState.errors.lines?.root && (
                  <FieldError errors={[form.formState.errors.lines.root]} />
                )}
                {form.formState.errors.lines?.message && (
                  <FieldError>{form.formState.errors.lines.message}</FieldError>
                )}
                <div>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={lineRows.fields.length >= MAX_LINES}
                    onClick={addLine}
                  >
                    <Plus />
                    เพิ่มบรรทัด
                  </Button>
                </div>
              </Field>

              {form.formState.errors.root && (
                <Field data-invalid>
                  <FieldError>{form.formState.errors.root.message}</FieldError>
                </Field>
              )}
            </FieldGroup>
            <DialogFooter className="mt-4 items-center">
              {saveHint && <p className="mr-auto text-sm text-muted-foreground">{saveHint}</p>}
              <Button type="button" variant="outline" onClick={() => close(false)}>
                ยกเลิก
              </Button>
              <Button type="submit" disabled={!canSave || form.formState.isSubmitting}>
                {form.formState.isSubmitting ? 'กำลังบันทึก...' : 'บันทึกเบิกจ่าย'}
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  )
}
