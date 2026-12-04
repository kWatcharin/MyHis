import { formatThaiNumericDate } from '@/lib/date'

import type { StockIssueLot } from '../stockApi'

export const formatCount = (value: number) => value.toLocaleString('th-TH')

// "3 แผง × 10 = 30 เม็ด" — สูตรแปลงเป็นหน่วยฐานแสดงคู่กับค่าที่กรอกเสมอ ให้ตรวจด้วยตาได้ (CLAUDE.md)
export function quantityFormula(
  quantity: number,
  unitName: string,
  factor: number,
  baseUnitName: string,
): string {
  if (factor === 1) return `${formatCount(quantity)} ${baseUnitName}`
  return `${formatCount(quantity)} ${unitName} × ${formatCount(factor)} = ${formatCount(quantity * factor)} ${baseUnitName}`
}

// "lot A123 (หมด 31/03/2570) 20 เม็ด · ล็อตไม่ระบุ 10 เม็ด" — ล็อตที่ FEFO เลือก/ที่ถูกตัด (หน่วยฐาน)
export function formatIssueLots(lots: StockIssueLot[], baseUnitName: string): string {
  return lots
    .map((lot) => {
      const name = lot.lotNo === null ? 'ล็อตไม่ระบุ' : `lot ${lot.lotNo}`
      const expiry = lot.expiryDate === null ? '' : ` (หมด ${formatThaiNumericDate(lot.expiryDate)})`
      return `${name}${expiry} ${formatCount(lot.quantity)} ${baseUnitName}`
    })
    .join(' · ')
}
