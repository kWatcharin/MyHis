import { Ban, Eye } from 'lucide-react'
import { useCallback, useMemo, useState } from 'react'

import { AddButton, EditButton } from '@/components/layout/ActionButtons'
import { ListState } from '@/components/layout/ListState'
import { ListToolbar } from '@/components/layout/ListToolbar'
import { PageHeader } from '@/components/layout/PageHeader'
import { SearchForm } from '@/components/layout/SearchForm'
import { TablePagination } from '@/components/layout/TablePagination'
import { usePagination } from '@/components/layout/usePagination'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { useAdminList } from '@/features/admin/useAdminList'
import type { Patient } from '@/features/patients/patientsApi'
import { patientsApi } from '@/features/patients/patientsApi'
import { usePagePermissions } from '@/features/role-preview/usePagePermissions'
import { formatThaiDate } from '@/lib/date'
import { notify } from '@/lib/notify'
import { hasCriteria, textIncludes } from '@/lib/search'
import type { SearchValues } from '@/lib/search'

import { CancelDocumentDialog } from '../CancelDocumentDialog'
import type { IssueHeaderInput, IssueInput, IssueOptions, StockIssue, StockIssueDetail } from '../stockApi'
import { stockApi } from '../stockApi'
import { IssueSaveError, issueErrorMessage } from './issueErrors'
import { StockIssueDetailDialog } from './StockIssueDetailDialog'
import { StockIssueFormDialog } from './StockIssueFormDialog'
import { StockIssueHeaderDialog } from './StockIssueHeaderDialog'

const STATUS_OPTIONS = [
  { value: 'active', label: 'ปกติ' },
  { value: 'cancelled', label: 'ยกเลิกแล้ว' },
]

// หน้าเบิกจ่าย (กลุ่มเมนู "คลัง" — backend/src/stock) ใบเบิกเรียงวันที่เบิกใหม่→เก่าจาก backend
// บันทึกแล้วตัดคลังทันทีแบบ FEFO: แก้ได้แค่ข้อความหัวใบ, ผิดต้องยกเลิกทั้งใบ (สิทธิ์ "ลบ" ของหน้านี้ = ยกเลิก)
// ชื่อ/HN ผู้ป่วยที่ผูกกับบรรทัด: โหลด GET /patients เฉพาะผู้มี patient.view — ไม่มีสิทธิ์ = ไม่ยิงเลย เห็นแค่ "ผูกผู้ป่วย"
export function StockIssuesPage() {
  const { canCreate, canUpdate, canDelete } = usePagePermissions('stock_issue')
  const { canView: canViewPatients } = usePagePermissions('patient')
  const { items: issues, status, refetch } = useAdminList(stockApi.listIssues)
  const [options, setOptions] = useState<IssueOptions | null>(null)
  const [isCreating, setIsCreating] = useState(false)
  // เปลี่ยนทุกครั้งที่เปิดฟอร์มเบิก = ได้ฟอร์มใหม่ทั้งชุด (reset ของ react-hook-form ทิ้งค่าบรรทัดของรอบก่อนค้างไว้ได้)
  const [formKey, setFormKey] = useState(0)
  const [viewing, setViewing] = useState<StockIssue | null>(null)
  const [detail, setDetail] = useState<StockIssueDetail | null>(null)
  const [detailFailed, setDetailFailed] = useState(false)
  const [editing, setEditing] = useState<StockIssue | null>(null)
  const [cancelling, setCancelling] = useState<StockIssue | null>(null)
  // ทะเบียนผู้ป่วย (null = ยังไม่ได้โหลด/โหลดไม่สำเร็จ) ใช้ทั้งช่องเลือกในฟอร์มและชื่อในรายละเอียด
  const [patients, setPatients] = useState<Patient[] | null>(null)
  const [patientsFailed, setPatientsFailed] = useState(false)
  // เงื่อนไขค้นหาที่ใช้กรองจริง (เปลี่ยนเมื่อกดปุ่ม "ค้นหา") — ช่องที่กรอกต้องตรงทุกช่อง
  const [criteria, setCriteria] = useState<SearchValues>({})

  // ตัวเลือกช่องค้นหา "ปีงบประมาณ" = ปีที่มีใบเบิกอยู่จริง (ใหม่ก่อน ตามที่ backend เรียงมา)
  const yearOptions = useMemo(() => {
    const years = new Map<string, string>()
    for (const issue of issues) {
      if (!years.has(issue.budgetYearId)) years.set(issue.budgetYearId, issue.budgetYear)
    }
    return [...years].map(([value, label]) => ({ value, label }))
  }, [issues])

  // ปลายทางที่เคยกรอก (จากใบที่โหลดมา ใหม่ก่อน) — เสนอในช่องแก้หัวใบ
  const knownDestinations = useMemo(() => [...new Set(issues.map((issue) => issue.destination))], [issues])

  const visibleIssues = issues.filter(
    (issue) =>
      (textIncludes(issue.docNo, criteria.docNo ?? '') || textIncludes(issue.refNo, criteria.docNo ?? '')) &&
      textIncludes(issue.destination, criteria.destination ?? '') &&
      (!criteria.budgetYear || issue.budgetYearId === criteria.budgetYear) &&
      (!criteria.status || (criteria.status === 'cancelled') === (issue.cancelledAt !== null)),
  )
  const pagination = usePagination(visibleIssues)
  const rowOffset = (pagination.props.page - 1) * pagination.props.pageSize

  const loadPatients = useCallback(async () => {
    setPatientsFailed(false)
    try {
      setPatients(await patientsApi.list())
    } catch {
      setPatients(null)
      setPatientsFailed(true)
    }
  }, [])

  // ตัวเลือกของฟอร์ม (และทะเบียนผู้ป่วยถ้ามีสิทธิ์) โหลดใหม่ทุกครั้งที่เปิดฟอร์ม — ของ/ผู้ป่วยอาจเปลี่ยนระหว่างที่หน้าเปิดค้าง
  const openCreate = useCallback(async () => {
    setOptions(null)
    setFormKey((key) => key + 1)
    setIsCreating(true)
    if (canViewPatients) void loadPatients()
    try {
      setOptions(await stockApi.issueOptions())
    } catch {
      notify.error('โหลดตัวเลือกรายการ/ปีงบประมาณไม่สำเร็จ ลองรีเฟรชหน้า')
    }
  }, [canViewPatients, loadPatients])

  const openDetail = async (issue: StockIssue) => {
    setViewing(issue)
    setDetail(null)
    setDetailFailed(false)
    if (issue.hasPatient && canViewPatients && patients === null) void loadPatients()
    try {
      setDetail(await stockApi.getIssue(issue.id))
    } catch {
      setDetailFailed(true)
    }
  }

  const handleCreate = async (input: IssueInput) => {
    let docNo: string
    try {
      docNo = (await stockApi.createIssue(input)).docNo
    } catch (err) {
      throw new IssueSaveError(err)
    }
    await refetch()
    notify.created(`บันทึกเบิกจ่ายแล้ว เลขที่ ${docNo}`)
  }

  const handleUpdate = async (input: IssueHeaderInput) => {
    if (!editing) return
    try {
      await stockApi.updateIssue(editing.id, input)
    } catch (err) {
      throw new Error(issueErrorMessage(err))
    }
    await refetch()
    notify.updated(`แก้ไขใบเบิก ${editing.docNo} แล้ว`)
  }

  const handleCancel = async (reason: string) => {
    if (!cancelling) return
    try {
      await stockApi.cancelIssue(cancelling.id, reason)
    } catch (err) {
      throw new Error(issueErrorMessage(err))
    }
    await refetch()
    notify.deleted(`ยกเลิกใบเบิก ${cancelling.docNo} แล้ว`)
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        fallbackTitle="เบิกจ่าย"
        description="บันทึกการเบิกของออกจากคลัง ระบบตัดล็อตที่หมดอายุก่อนให้เอง (FEFO) บันทึกแล้วตัดคลังทันที"
      />

      <SearchForm
        id="stock-issue-search"
        ariaLabel="ค้นหาใบเบิก"
        fields={[
          { name: 'docNo', label: 'เลขที่ใบเบิก / เลขอ้างอิง', placeholder: 'เช่น WD2570-0001' },
          { name: 'destination', label: 'ปลายทาง' },
          { name: 'budgetYear', label: 'ปีงบประมาณ', type: 'select', options: yearOptions, allLabel: 'ทุกปี' },
          { name: 'status', label: 'สถานะ', type: 'select', options: STATUS_OPTIONS, allLabel: 'ทุกสถานะ' },
        ]}
        onSearch={(values) => {
          setCriteria(values)
          pagination.reset()
        }}
      />

      <ListToolbar
        ready={status === 'ready'}
        total={issues.length}
        shown={visibleIssues.length}
        filtered={hasCriteria(criteria)}
      >
        {canCreate && <AddButton onClick={() => void openCreate()}>เบิกของ</AddButton>}
      </ListToolbar>

      <Card>
        <CardContent className="flex flex-col gap-3 px-0 sm:px-2">
          {status === 'loading' && <ListState kind="loading" />}
          {status === 'error' && <ListState kind="error">โหลดข้อมูลไม่สำเร็จ ลองรีเฟรชหน้า</ListState>}
          {status === 'ready' && issues.length === 0 && (
            <ListState kind="empty">ยังไม่มีใบเบิก กด &quot;+ เบิกของ&quot; เพื่อเริ่มต้น</ListState>
          )}
          {status === 'ready' && issues.length > 0 && visibleIssues.length === 0 && (
            <ListState kind="noMatch">
              ไม่พบใบเบิกที่ตรงกับเงื่อนไข กด &quot;ล้างข้อมูล&quot; เพื่อดูทั้งหมด
            </ListState>
          )}
          {status === 'ready' && visibleIssues.length > 0 && (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>ลำดับ</TableHead>
                  <TableHead>เลขที่</TableHead>
                  <TableHead>วันที่เบิก</TableHead>
                  <TableHead>ปลายทาง</TableHead>
                  <TableHead className="text-right">บรรทัด</TableHead>
                  <TableHead>ผู้ป่วย</TableHead>
                  <TableHead>ผู้เบิก</TableHead>
                  <TableHead>สถานะ</TableHead>
                  <TableHead className="text-right">จัดการ</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {pagination.pagedItems.map((issue, index) => {
                  const cancelled = issue.cancelledAt !== null
                  return (
                    <TableRow key={issue.id}>
                      <TableCell className="text-muted-foreground">{rowOffset + index + 1}</TableCell>
                      <TableCell className="font-medium whitespace-nowrap">{issue.docNo}</TableCell>
                      <TableCell className="whitespace-nowrap">{formatThaiDate(issue.issuedOn)}</TableCell>
                      <TableCell>{issue.destination}</TableCell>
                      <TableCell className="text-right text-muted-foreground">{issue.lineCount}</TableCell>
                      <TableCell>
                        {issue.hasPatient ? <Badge variant="info">ผูกผู้ป่วย</Badge> : <span className="text-muted-foreground">—</span>}
                      </TableCell>
                      <TableCell className="text-muted-foreground">{issue.createdByName}</TableCell>
                      <TableCell>
                        <Badge variant={cancelled ? 'danger' : 'success'}>
                          {cancelled ? 'ยกเลิกแล้ว' : 'ปกติ'}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-right whitespace-nowrap">
                        <Button variant="outline" size="sm" onClick={() => void openDetail(issue)}>
                          <Eye />
                          ดู
                        </Button>
                        {canUpdate && !cancelled && <EditButton onClick={() => setEditing(issue)} />}
                        {canDelete && !cancelled && (
                          <Button variant="danger" size="sm" onClick={() => setCancelling(issue)}>
                            <Ban />
                            ยกเลิก
                          </Button>
                        )}
                      </TableCell>
                    </TableRow>
                  )
                })}
              </TableBody>
            </Table>
          )}
          {status === 'ready' && visibleIssues.length > 0 && <TablePagination {...pagination.props} />}
        </CardContent>
      </Card>

      <StockIssueFormDialog
        key={formKey}
        open={isCreating}
        onOpenChange={setIsCreating}
        options={options}
        canLinkPatients={canViewPatients}
        patients={patients}
        patientsFailed={patientsFailed}
        onSubmit={handleCreate}
      />
      <StockIssueDetailDialog
        issue={viewing}
        detail={detail}
        failed={detailFailed}
        patients={canViewPatients ? patients : null}
        onOpenChange={(open) => {
          if (!open) setViewing(null)
        }}
      />
      <StockIssueHeaderDialog
        issue={editing}
        destinations={knownDestinations}
        onOpenChange={(open) => {
          if (!open) setEditing(null)
        }}
        onSubmit={handleUpdate}
      />
      <CancelDocumentDialog
        title={cancelling ? `ยกเลิกใบเบิก ${cancelling.docNo}` : null}
        description="ระบบจะคืนของทุกบรรทัดในใบนี้เข้าล็อตเดิม (ใบเดิมยังอยู่ในรายการพร้อมสถานะยกเลิก) ยกเลิกแล้วทำย้อนไม่ได้"
        inputId="issue-cancel-reason"
        confirmLabel="ยกเลิกใบเบิก"
        reasonHint="เช่น เบิกผิดรายการ, กรอกจำนวนผิด"
        onOpenChange={(open) => {
          if (!open) setCancelling(null)
        }}
        onConfirm={handleCancel}
      />
    </div>
  )
}
