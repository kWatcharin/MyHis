import { ApiError } from '@/lib/api'

// ข้อความ error ที่รู้จักจาก backend (backend/src/stock/service/issues.rs) แปลงเป็นไทย
const ISSUE_ERRORS: Record<string, string> = {
  'at least one line is required': 'เพิ่มรายการอย่างน้อย 1 บรรทัด',
  'too many lines': 'ใบเบิกหนึ่งใบมีได้ไม่เกิน 100 บรรทัด',
  'unknown budget year': 'ไม่พบปีงบประมาณที่เลือก (อาจถูกลบไปแล้ว) ปิดแล้วเปิดฟอร์มใหม่',
  'budget year is inactive': 'ปีงบประมาณที่เลือกถูกปิดใช้งาน เลือกปีอื่น',
  'issued date is outside the budget year': 'วันที่เบิกไม่อยู่ในช่วงของปีงบประมาณที่เลือก',
  'issued date must not be in the future': 'วันที่เบิกต้องไม่เกินวันนี้',
  'unknown item': 'ไม่พบรายการที่เลือก (อาจถูกลบไปแล้ว) ปิดแล้วเปิดฟอร์มใหม่',
  'unit is not a unit of this item': 'หน่วยที่เลือกไม่ใช่หน่วยของรายการ (หน่วยแปลงอาจถูกแก้) ปิดแล้วเปิดฟอร์มใหม่',
  'quantity must be greater than 0': 'จำนวนต้องมากกว่า 0',
  'quantity is too large': 'จำนวนมากเกินไป (ไม่เกิน 10,000,000 หน่วยฐานต่อบรรทัด)',
  'item cannot be linked to a patient': 'มีรายการที่ผูกผู้ป่วยไม่ได้ (ตั้งค่ารายการอาจถูกแก้) ปิดแล้วเปิดฟอร์มใหม่',
  'unknown patient': 'ไม่พบผู้ป่วยที่เลือก (อาจถูกลบไปแล้ว) เลือกผู้ป่วยใหม่',
  'patient is inactive': 'ผู้ป่วยที่เลือกถูกปิดใช้งาน เลือกผู้ป่วยใหม่',
  'duplicate item for the same patient': 'รายการเดียวกันของผู้ป่วยคนเดียวกันซ้ำในใบ รวมเป็นบรรทัดเดียว',
  'destination is required': 'กรอกปลายทาง/เหตุผลการเบิก',
  'insufficient stock': 'ของไม่พอ อาจมีการเบิกตัดหน้า ตรวจบรรทัดที่ไฮไลต์แล้วแก้จำนวน',
  'item changed while saving, please try again': 'รายการถูกแก้ไขระหว่างบันทึก ปิดแล้วเปิดฟอร์มใหม่',
  'issue is cancelled': 'ใบเบิกนี้ถูกยกเลิกแล้ว แก้ไขไม่ได้',
  'issue is already cancelled': 'ใบเบิกนี้ถูกยกเลิกไปแล้ว',
  'an item on this issue has been deleted': 'มีรายการในใบนี้ถูกลบไปแล้ว ยกเลิกใบไม่ได้',
  'cancel reason is required': 'กรอกเหตุผลที่ยกเลิก',
}

export function issueErrorMessage(err: unknown): string {
  if (err instanceof ApiError) {
    const known = ISSUE_ERRORS[err.message]
    if (known) return known
    if (err.message.endsWith('characters')) return 'ข้อความยาวเกินกำหนด'
    if (err.status === 404) return 'ไม่พบใบเบิกนี้ (อาจถูกลบไปแล้ว) ลองรีเฟรชหน้า'
    // บรรทัดผูกผู้ป่วยต้องมีสิทธิ์ดูผู้ป่วยด้วย (backend ตรวจก่อนอย่างอื่น)
    if (err.status === 403) return 'ไม่มีสิทธิ์ทำรายการนี้ (ผูกผู้ป่วยต้องมีสิทธิ์ดูผู้ป่วยด้วย)'
  }
  return 'เกิดข้อผิดพลาด ลองใหม่อีกครั้ง'
}

// 409 ของไม่พอ: body = { error, itemId, available } — available = หน่วยฐานที่ยังเบิกได้ ณ วันที่เบิก
export function insufficientStockOf(err: unknown): { itemId: string; available: number } | null {
  if (!(err instanceof ApiError) || err.status !== 409 || err.message !== 'insufficient stock') return null
  const body = err.body
  if (typeof body !== 'object' || body === null) return null
  const { itemId, available } = body as { itemId?: unknown; available?: unknown }
  if (typeof itemId !== 'string' || typeof available !== 'number') return null
  return { itemId, available }
}

// error ที่หน้าโยนกลับให้ฟอร์มเบิก: ข้อความไทย + ข้อมูลของไม่พอ (ถ้าเป็น 409 ของไม่พอ) ให้ฟอร์มไฮไลต์บรรทัด
export class IssueSaveError extends Error {
  readonly shortage: { itemId: string; available: number } | null

  constructor(err: unknown) {
    super(issueErrorMessage(err))
    this.name = 'IssueSaveError'
    this.shortage = insufficientStockOf(err)
  }
}
