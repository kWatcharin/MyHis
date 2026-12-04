import type { ReactNode } from 'react'

import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { patientLabel } from '@/features/patients/patientName'
import type { Patient } from '@/features/patients/patientsApi'
import { formatThaiDate, formatThaiDateTime } from '@/lib/date'

import type { StockIssue, StockIssueDetail } from '../stockApi'
import { formatIssueLots, quantityFormula } from './issueFormat'

function InfoRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-0.5">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="text-sm">{children}</dd>
    </div>
  )
}

// ผู้ป่วยที่ผูกกับบรรทัด — ชื่อ/HN เห็นเฉพาะเมื่อหน้าโหลดทะเบียนมาได้ (มี patient.view) ที่เหลือเห็นแค่ "ผูกผู้ป่วย"
function linkedPatient(patientId: string, patients: Patient[] | null): string {
  if (patients === null) return 'ผูกผู้ป่วย'
  const patient = patients.find((p) => p.id === patientId)
  // ผู้ป่วยถูกลบหลังเบิก (soft delete) — GET /patients ไม่คืนแล้ว แต่ใบยังเก็บ uuid ไว้
  return patient ? patientLabel(patient) : 'ผูกผู้ป่วย (ไม่พบในทะเบียน)'
}

interface StockIssueDetailDialogProps {
  // แถวจากรายการ (แสดงหัวใบได้ทันที) + รายละเอียดที่โหลดตามมา (null = กำลังโหลด/โหลดไม่สำเร็จ)
  issue: StockIssue | null
  detail: StockIssueDetail | null
  failed: boolean
  // ทะเบียนผู้ป่วย (null = ไม่มีสิทธิ์ดู/ยังไม่ได้โหลด/โหลดไม่สำเร็จ → แสดงแค่ "ผูกผู้ป่วย")
  patients: Patient[] | null
  onOpenChange: (open: boolean) => void
}

// ดูใบเบิก: หัวใบ + สถานะยกเลิก + บรรทัดพร้อมสูตรแปลงหน่วยและล็อตที่ถูกตัด (FEFO)
export function StockIssueDetailDialog({
  issue,
  detail,
  failed,
  patients,
  onOpenChange,
}: StockIssueDetailDialogProps) {
  const shown = detail ?? issue
  return (
    <Dialog open={issue !== null} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>ใบเบิก {shown?.docNo}</DialogTitle>
        </DialogHeader>
        {shown && (
          <div className="flex flex-col gap-4">
            {shown.cancelledAt && (
              <div className="rounded-lg border border-danger/40 bg-danger/10 px-3 py-2 text-sm">
                <p className="font-medium text-danger-ink">
                  ยกเลิกแล้ว ของในใบนี้ถูกคืนเข้าล็อตเดิมแล้ว
                </p>
                <p className="text-muted-foreground">
                  โดย {shown.cancelledByName ?? '—'} · {formatThaiDateTime(shown.cancelledAt)}
                </p>
                <p>เหตุผล: {shown.cancelReason}</p>
              </div>
            )}
            <dl className="grid grid-cols-2 gap-3 sm:grid-cols-3">
              <InfoRow label="วันที่เบิก">{formatThaiDate(shown.issuedOn)}</InfoRow>
              <InfoRow label="ปีงบประมาณ">{shown.budgetYear}</InfoRow>
              <InfoRow label="ปลายทาง">{shown.destination}</InfoRow>
              <InfoRow label="เลขที่เอกสารอ้างอิง">{shown.refNo ?? '—'}</InfoRow>
              <InfoRow label="ผู้เบิก">
                {shown.createdByName}
                <span className="block text-xs text-muted-foreground">
                  บันทึก {formatThaiDateTime(shown.createdAt)}
                </span>
              </InfoRow>
            </dl>
            {shown.note && (
              <dl>
                <InfoRow label="หมายเหตุ">
                  <span className="whitespace-pre-wrap">{shown.note}</span>
                </InfoRow>
              </dl>
            )}

            {detail === null ? (
              <p className="py-4 text-sm text-muted-foreground">
                {failed ? 'โหลดรายการในใบไม่สำเร็จ ลองปิดแล้วเปิดใหม่' : 'กำลังโหลดรายการ...'}
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>ลำดับ</TableHead>
                    <TableHead>รายการ</TableHead>
                    <TableHead className="text-right">จำนวน</TableHead>
                    <TableHead>ล็อตที่ตัด</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {detail.lines.map((line, index) => (
                    <TableRow key={line.id}>
                      <TableCell className="align-top text-muted-foreground">{index + 1}</TableCell>
                      <TableCell className="align-top">
                        <span className="font-medium">{line.itemName}</span>
                        {line.patientId && (
                          <span className="block text-xs text-muted-foreground">
                            {linkedPatient(line.patientId, patients)}
                          </span>
                        )}
                      </TableCell>
                      <TableCell className="text-right align-top whitespace-nowrap">
                        {quantityFormula(line.quantity, line.unitName, line.unitFactor, line.baseUnitName)}
                      </TableCell>
                      <TableCell className="align-top text-sm whitespace-normal text-muted-foreground">
                        {formatIssueLots(line.lots, line.baseUnitName)}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </div>
        )}
      </DialogContent>
    </Dialog>
  )
}
