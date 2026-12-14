import { Navigate, Route, Routes } from 'react-router'

import { AppShell } from '@/components/layout/AppShell'
import { BudgetYearsSettingsPage } from '@/features/admin/budget-years/BudgetYearsSettingsPage'
import { DiseasesSettingsPage } from '@/features/admin/diseases/DiseasesSettingsPage'
import { ItemCategoriesSettingsPage } from '@/features/admin/item-categories/ItemCategoriesSettingsPage'
import { ItemsSettingsPage } from '@/features/admin/items/ItemsSettingsPage'
import { ItemUnitsSettingsPage } from '@/features/admin/item-units/ItemUnitsSettingsPage'
import { LabsSettingsPage } from '@/features/admin/labs/LabsSettingsPage'
import { NationalitiesSettingsPage } from '@/features/admin/nationalities/NationalitiesSettingsPage'
import { PagesSettingsPage } from '@/features/admin/pages/PagesSettingsPage'
import { PatientGroupsSettingsPage } from '@/features/admin/patient-groups/PatientGroupsSettingsPage'
import { PrenamesSettingsPage } from '@/features/admin/prenames/PrenamesSettingsPage'
import { RolesSettingsPage } from '@/features/admin/roles/RolesSettingsPage'
import { AiChatPage } from '@/features/ai/chat/AiChatPage'
import { ActivityHistoryPage } from '@/features/audit/activity-history/ActivityHistoryPage'
import { AuthHistoryPage } from '@/features/audit/auth-history/AuthHistoryPage'
import { RequireAuth } from '@/features/auth/RequireAuth'
import { LoginPage } from '@/features/auth/LoginPage'
import { DashboardPage } from '@/features/dashboard/DashboardPage'
import { NotFoundPage } from '@/features/errors/NotFoundPage'
import { LabVisitGroupDetailPage } from '@/features/lab-visits/group-detail/LabVisitGroupDetailPage'
import { LabVisitGroupsPage } from '@/features/lab-visits/groups/LabVisitGroupsPage'
import { LabVisitPrintPage } from '@/features/lab-visits/print/LabVisitPrintPage'
import { PatientsPage } from '@/features/patients/PatientsPage'
import { RegisterPage } from '@/features/registration/RegisterPage'
import { SqlConsolePage } from '@/features/sql-console/SqlConsolePage'
import { StockIssuesPage } from '@/features/stock/issues/StockIssuesPage'
import { StockReceiptsPage } from '@/features/stock/receipts/StockReceiptsPage'
import { UsersPage } from '@/features/users/UsersPage'

// หน้าตั้งค่า master ที่สร้างจาก MasterSettingsPage + config (ดู features/admin/master/) — เข้าหน้าได้ด้วยสิทธิ์
// "ดู" ของหน้านั้น (path ต้องตรงกับ route ของหน้าที่ seed ใน migration)
const MASTER_SETTINGS_ROUTES = [
  { path: '/settings/prenames', permission: 'prename.view', element: <PrenamesSettingsPage /> },
  { path: '/settings/nationalities', permission: 'nationality.view', element: <NationalitiesSettingsPage /> },
  { path: '/settings/patient-groups', permission: 'patient_group.view', element: <PatientGroupsSettingsPage /> },
  { path: '/settings/labs', permission: 'lab.view', element: <LabsSettingsPage /> },
  { path: '/settings/item-categories', permission: 'item_category.view', element: <ItemCategoriesSettingsPage /> },
  { path: '/settings/item-units', permission: 'item_unit.view', element: <ItemUnitsSettingsPage /> },
]

function App() {
  return (
    <Routes>
      <Route path="/login" element={<LoginPage />} />
      {/* ลงทะเบียน/ตั้งรหัสผ่านใหม่จากลิงก์ที่แอดมินออกให้ (/register#<token>) — สาธารณะ ไม่ต้อง login */}
      <Route path="/register" element={<RegisterPage />} />
      {/* หน้าเอกสารพร้อมพิมพ์ (ส่งออก PDF) — นอกโครงหน้าหลัก (ไม่มี sidebar) แต่ยังต้อง login + สิทธิ์ส่งออก (lab_visit.export) */}
      <Route
        path="/lab/appointments/:id/print"
        element={
          <RequireAuth permission="lab_visit.export">
            <LabVisitPrintPage />
          </RequireAuth>
        }
      />
      <Route
        element={
          <RequireAuth>
            <AppShell />
          </RequireAuth>
        }
      >
        <Route path="/dashboard" element={<DashboardPage />} />
        <Route
          path="/patients"
          element={
            <RequireAuth permission="patient.view">
              <PatientsPage />
            </RequireAuth>
          }
        />
        <Route
          path="/lab/appointments"
          element={
            <RequireAuth permission="lab_visit.view">
              <LabVisitGroupsPage />
            </RequireAuth>
          }
        />
        <Route
          path="/lab/appointments/:id"
          element={
            <RequireAuth permission="lab_visit.view">
              <LabVisitGroupDetailPage />
            </RequireAuth>
          }
        />
        {/* จัดการบัญชีผู้ใช้ (กลุ่มเมนู "ลงทะเบียน") — API /users ต้อง user.view (แก้/สร้างตรวจราย action) */}
        <Route
          path="/users"
          element={
            <RequireAuth permission="user.view">
              <UsersPage />
            </RequireAuth>
          }
        />
        <Route
          path="/settings/roles"
          element={
            <RequireAuth permission="role.view">
              <RolesSettingsPage />
            </RequireAuth>
          }
        />
        <Route
          path="/settings/pages"
          element={
            <RequireAuth permission="page.view">
              <PagesSettingsPage />
            </RequireAuth>
          }
        />
        <Route
          path="/settings/budget-years"
          element={
            <RequireAuth permission="budget_year.view">
              <BudgetYearsSettingsPage />
            </RequireAuth>
          }
        />
        <Route
          path="/settings/diseases"
          element={
            <RequireAuth permission="disease.view">
              <DiseasesSettingsPage />
            </RequireAuth>
          }
        />
        {/* รายการคลัง: ฟอร์มมีหมวด/หน่วยฐาน/หน่วยแปลง จึงเป็นหน้าเฉพาะ (หมวด/หน่วยนับอยู่ใน MASTER_SETTINGS_ROUTES) */}
        <Route
          path="/settings/items"
          element={
            <RequireAuth permission="item.view">
              <ItemsSettingsPage />
            </RequireAuth>
          }
        />
        {/* รับเข้า (เพจย่อยของกลุ่ม "คลัง") — ใบรับ + ยอดยกมา ลงคลังทันทีที่บันทึก */}
        <Route
          path="/stock/receipts"
          element={
            <RequireAuth permission="stock_receipt.view">
              <StockReceiptsPage />
            </RequireAuth>
          }
        />
        {/* เบิกจ่าย (เพจย่อยของกลุ่ม "คลัง") — ตัดคลังแบบ FEFO ทันทีที่บันทึก */}
        <Route
          path="/stock/issues"
          element={
            <RequireAuth permission="stock_issue.view">
              <StockIssuesPage />
            </RequireAuth>
          }
        />
        {MASTER_SETTINGS_ROUTES.map(({ path, permission, element }) => (
          <Route
            key={path}
            path={path}
            element={<RequireAuth permission={permission}>{element}</RequireAuth>}
          />
        ))}
        {/* ประวัติการเข้าออก (เพจย่อยของ "ประวัติ") — login/logout ของผู้ใช้ทุกคน */}
        <Route
          path="/audit/auth"
          element={
            <RequireAuth permission="audit.view">
              <AuthHistoryPage />
            </RequireAuth>
          }
        />
        {/* ประวัติการใช้งาน (เพจย่อยของ "ประวัติ") — เพิ่ม/แก้ไข/ลบ/ส่งออก ของทุกหน้า */}
        <Route
          path="/audit/activities"
          element={
            <RequireAuth permission="audit.view">
              <ActivityHistoryPage />
            </RequireAuth>
          }
        />
        {/* หน้า SQL (เพจ "SQL" ใต้กลุ่ม "ข้อมูล") — รัน SQL อ่านอย่างเดียว ทุกครั้งถูกบันทึกในประวัติการใช้งาน */}
        <Route
          path="/data/script"
          element={
            <RequireAuth permission="sql.view">
              <SqlConsolePage />
            </RequireAuth>
          }
        />
        {/* แชต AI (เพจ "Chat" ใต้กลุ่ม "AI") — หน้าตัวอย่าง ตอบปลอมในหน้าเว็บ ยังไม่ต่อ chatbot */}
        <Route
          path="/ai/chat"
          element={
            <RequireAuth permission="ai_chat.view">
              <AiChatPage />
            </RequireAuth>
          }
        />
        {/* path ที่ไม่มีอยู่จริง: แสดงหน้า not found ในโครงหน้าหลัก พร้อมปุ่มกลับ Dashboard */}
        <Route path="*" element={<NotFoundPage />} />
      </Route>
      <Route path="/" element={<Navigate to="/dashboard" replace />} />
    </Routes>
  )
}

export default App
