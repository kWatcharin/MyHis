import { api, seg } from '@/lib/api'

// ตรงกับ DTO ของ backend เป๊ะ ๆ (backend/src/stock/dto.rs) — id ทุกตัว = uuid, วันที่ = "YYYY-MM-DD", เวลา = ISO (UTC)
// จำนวนเป็นหน่วยฐานของรายการ ยกเว้น quantity ของบรรทัด (หน่วยที่กรอก) — baseQuantity = quantity × unitFactor

export type ReceiptType = 'receive' | 'opening'

export const RECEIPT_TYPE_LABELS: Record<ReceiptType, string> = {
  receive: 'รับเข้า',
  opening: 'ยอดยกมา',
}

export interface StockReceipt {
  id: string
  // เช่น RC2570-0001 (รันต่อปีงบ)
  docNo: string
  budgetYearId: string
  budgetYear: string
  receiptType: ReceiptType
  receivedOn: string
  source: string | null
  refNo: string | null
  note: string | null
  lineCount: number
  // ผู้รับ (ผู้บันทึกใบ)
  createdByName: string
  createdAt: string
  // null = ยังไม่ยกเลิก
  cancelledByName: string | null
  cancelledAt: string | null
  cancelReason: string | null
}

export interface StockReceiptLine {
  itemId: string
  itemName: string
  lotNo: string | null
  expiryDate: string | null
  unitName: string
  // หน่วยฐานต่อ 1 หน่วยที่กรอก ณ วันรับ
  unitFactor: number
  quantity: number
  baseQuantity: number
  baseUnitName: string
}

export interface StockReceiptDetail extends StockReceipt {
  lines: StockReceiptLine[]
}

export interface StockReceiptLineInput {
  itemId: string
  // หน่วยฐานหรือหน่วยแปลงของรายการ
  unitId: string
  quantity: number
  // รายการที่ไม่ติดตามล็อต/วันหมดอายุ = null
  lotNo: string | null
  expiryDate: string | null
}

export interface StockReceiptInput {
  receiptType: ReceiptType
  budgetYearId: string
  receivedOn: string
  source: string | null
  refNo: string | null
  note: string | null
  lines: StockReceiptLineInput[]
}

// แก้ได้แค่ข้อความหัวใบ — ส่งครบสามช่อง (null = ล้าง)
export interface StockReceiptHeaderInput {
  source: string | null
  refNo: string | null
  note: string | null
}

export interface ReceiptUnitOption {
  id: string
  name: string
  factor: number
}

export interface ReceiptItemOption {
  id: string
  name: string
  categoryName: string
  baseUnitId: string
  baseUnitName: string
  trackLot: boolean
  trackExpiry: boolean
  // หน่วยแปลง เรียงตาม factor
  conversions: ReceiptUnitOption[]
}

export interface ReceiptBudgetYearOption {
  id: string
  year: string
  startDate: string
  endDate: string
}

// เฉพาะรายการ/ปีงบที่ใช้งานอยู่ + แหล่งที่มาที่เคยกรอก (ใช้ล่าสุดก่อน)
export interface ReceiptOptions {
  items: ReceiptItemOption[]
  budgetYears: ReceiptBudgetYearOption[]
  sources: string[]
}

export interface StockLot {
  lotNo: string
  expiryDate: string | null
  qtyOnHand: number
}

// ---------- ใบเบิก (backend/src/stock/dto/issues.rs) ----------

export interface StockIssue {
  id: string
  docNo: string
  budgetYearId: string
  budgetYear: string
  issuedOn: string
  destination: string
  refNo: string | null
  note: string | null
  lineCount: number
  // มีบรรทัดผูกผู้ป่วย — รายการแสดงป้ายโดยไม่ต้องรู้ว่าใคร
  hasPatient: boolean
  createdByName: string
  createdAt: string
  cancelledByName: string | null
  cancelledAt: string | null
  cancelReason: string | null
}

// ล็อตที่ถูกตัด (หน่วยฐาน) — lotNo null = ล็อตไม่ระบุ (รายการไม่ติดตามล็อต)
export interface StockIssueLot {
  lotNo: string | null
  expiryDate: string | null
  quantity: number
}

export interface StockIssueLine {
  id: string
  itemId: string
  itemName: string
  unitName: string
  unitFactor: number
  quantity: number
  baseQuantity: number
  baseUnitName: string
  // uuid ของผู้ป่วย (null = ไม่ผูก) — ชื่อ/HN หน้าเว็บ join กับ GET /patients เองเมื่อมี patient.view
  patientId: string | null
  lots: StockIssueLot[]
}

export interface StockIssueDetail extends StockIssue {
  lines: StockIssueLine[]
}

export interface IssueLineInput {
  itemId: string
  unitId: string
  quantity: number
  patientId: string | null
}

export interface IssueInput {
  budgetYearId: string
  issuedOn: string
  destination: string
  refNo: string | null
  note: string | null
  lines: IssueLineInput[]
}

// แก้ได้แค่ข้อความหัวใบ (ส่งครบทุกช่อง null = ล้าง) — ปลายทางบังคับ
export interface IssueHeaderInput {
  destination: string
  refNo: string | null
  note: string | null
}

// รายการที่ไม่ถูกลบและยังมีของ (รวมที่ปิดใช้งาน) — onHand รวมทุกล็อตรวมล็อตหมดอายุ (หน่วยฐาน)
export interface IssueItemOption {
  id: string
  name: string
  categoryName: string
  baseUnitId: string
  baseUnitName: string
  trackLot: boolean
  trackExpiry: boolean
  patientLinkable: boolean
  isActive: boolean
  onHand: number
  conversions: ReceiptUnitOption[]
}

export interface IssueOptions {
  items: IssueItemOption[]
  budgetYears: ReceiptBudgetYearOption[]
  destinations: string[]
}

// พรีวิว FEFO ไม่มี patientId (backend ปฏิเสธช่องที่ไม่รู้จัก)
export interface IssuePreviewInput {
  issuedOn: string
  lines: { itemId: string; unitId: string; quantity: number }[]
}

// ผลพรีวิวต่อบรรทัดตามลำดับที่ส่ง — short.available = หน่วยฐานที่ยังเบิกได้ ณ วันที่เบิก (หลังหักบรรทัดก่อนหน้า)
export type IssuePreviewLine =
  | { status: 'ok'; lots: StockIssueLot[] }
  | { status: 'short'; available: number }

export const stockApi = {
  listReceipts: () => api.get<StockReceipt[]>('/stock/receipts'),
  getReceipt: (id: string) => api.get<StockReceiptDetail>(`/stock/receipts/${seg(id)}`),
  // ตัวเลือกของฟอร์มใบรับ — ต้องมี stock_receipt.view (ไม่ต้องมีสิทธิ์หน้าตั้งค่ารายการ/ปีงบ)
  receiptOptions: () => api.get<ReceiptOptions>('/stock/receipts/options'),
  createReceipt: (input: StockReceiptInput) =>
    api.post<{ id: string; docNo: string }>('/stock/receipts', input),
  // PUT/ยกเลิก คืน 204 ไม่มี body — refetch list เองหลังบันทึก
  updateReceipt: (id: string, input: StockReceiptHeaderInput) =>
    api.put<void>(`/stock/receipts/${seg(id)}`, input),
  cancelReceipt: (id: string, reason: string) =>
    api.post<void>(`/stock/receipts/${seg(id)}/cancel`, { reason }),
  // ล็อตที่มีเลขของรายการ (มีของก่อน แล้วหมดอายุก่อน) — เติมช่อง lot/วันหมดอายุในฟอร์ม
  lots: (itemId: string) => api.get<StockLot[]>(`/stock/lots?item=${encodeURIComponent(itemId)}`),

  listIssues: () => api.get<StockIssue[]>('/stock/issues'),
  getIssue: (id: string) => api.get<StockIssueDetail>(`/stock/issues/${seg(id)}`),
  // ตัวเลือกของฟอร์มใบเบิก — ต้องมี stock_issue.view
  issueOptions: () => api.get<IssueOptions>('/stock/issues/options'),
  // FEFO ตัวเดียวกับตอนบันทึก อ่านอย่างเดียว — ต้องมี stock_issue.create
  previewIssue: (input: IssuePreviewInput) =>
    api.post<IssuePreviewLine[]>('/stock/issues/preview', input),
  createIssue: (input: IssueInput) =>
    api.post<{ id: string; docNo: string }>('/stock/issues', input),
  updateIssue: (id: string, input: IssueHeaderInput) =>
    api.put<void>(`/stock/issues/${seg(id)}`, input),
  cancelIssue: (id: string, reason: string) =>
    api.post<void>(`/stock/issues/${seg(id)}/cancel`, { reason }),
}
