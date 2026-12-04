//! รูปแบบ JSON เข้า/ออกของใบเบิก — แยกจาก struct ของตาราง `id` ที่ออก API เป็น uuid เสมอ (รวมผู้ป่วย: `patientId`
//! คือ uuid ของผู้ป่วย ไม่มีชื่อ/HN — หน้าเว็บ join กับ `GET /patients` เองเมื่อมี `patient.view`)
//! การตรวจค่าทำที่ service ที่เดียว จำนวนทุกช่องเป็นหน่วยฐาน ยกเว้น `quantity` ของบรรทัด (หน่วยที่กรอก)

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{BudgetYearOption, UnitOption};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IssueLineRequest {
    pub item_id: Uuid,
    /// หน่วยฐานหรือหน่วยแปลงของรายการ
    pub unit_id: Uuid,
    /// จำนวนในหน่วย `unit_id`
    pub quantity: i32,
    /// uuid ของผู้ป่วย (null/ไม่ส่ง = ไม่ผูก) เฉพาะรายการที่ผูกผู้ป่วยได้
    pub patient_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateIssueRequest {
    pub budget_year_id: Uuid,
    pub issued_on: NaiveDate,
    pub destination: String,
    pub ref_no: Option<String>,
    pub note: Option<String>,
    pub lines: Vec<IssueLineRequest>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PreviewLineRequest {
    pub item_id: Uuid,
    pub unit_id: Uuid,
    pub quantity: i32,
}

/// พรีวิวล็อตที่จะถูกตัด — ส่งทั้งใบ (รายการเดียวกันหลายบรรทัดหักต่อกัน) ไม่ต้องส่งผู้ป่วย
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PreviewIssueRequest {
    pub issued_on: NaiveDate,
    pub lines: Vec<PreviewLineRequest>,
}

/// แก้ข้อความหัวใบ — ส่งครบสามช่อง (ปลายทางบังคับ, null/ว่าง = ล้างเลขอ้างอิง/หมายเหตุ)
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpdateIssueRequest {
    pub destination: String,
    pub ref_no: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CancelIssueRequest {
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueResponse {
    pub id: Uuid,
    pub doc_no: String,
    pub budget_year_id: Uuid,
    pub budget_year: String,
    pub issued_on: NaiveDate,
    pub destination: String,
    pub ref_no: Option<String>,
    pub note: Option<String>,
    pub line_count: i64,
    /// มีบรรทัดที่ผูกผู้ป่วย (หน้ารายการแสดงป้าย "ผูกผู้ป่วย")
    pub has_patient: bool,
    /// ผู้เบิก (ผู้บันทึกใบ)
    pub created_by_name: String,
    pub created_at: DateTime<Utc>,
    /// null = ยังไม่ยกเลิก
    pub cancelled_by_name: Option<String>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub cancel_reason: Option<String>,
}

/// ล็อตที่ถูกตัด (หน่วยฐาน) — `lotNo` null = ล็อตไม่ระบุ
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueLotResponse {
    pub lot_no: Option<String>,
    pub expiry_date: Option<NaiveDate>,
    pub quantity: i32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueLineResponse {
    pub id: Uuid,
    pub item_id: Uuid,
    pub item_name: String,
    pub unit_name: String,
    /// หน่วยฐานต่อ 1 หน่วยที่กรอก ณ วันเบิก
    pub unit_factor: i32,
    pub quantity: i32,
    /// quantity × unit_factor
    pub base_quantity: i32,
    pub base_unit_name: String,
    /// uuid ของผู้ป่วยที่ผูก (null = ไม่ผูก)
    pub patient_id: Option<Uuid>,
    /// ล็อตที่ถูกตัด เรียงวันหมดอายุใกล้ก่อน
    pub lots: Vec<IssueLotResponse>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetailResponse {
    #[serde(flatten)]
    pub issue: IssueResponse,
    pub lines: Vec<IssueLineResponse>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedIssueResponse {
    pub id: Uuid,
    pub doc_no: String,
}

/// ผลพรีวิวต่อบรรทัด: `{"status":"ok","lots":[…]}` หรือ `{"status":"short","available":n}`
#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum PreviewLineResponse {
    Ok { lots: Vec<IssueLotResponse> },
    Short { available: i32 },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueItemOption {
    pub id: Uuid,
    pub name: String,
    pub category_name: String,
    pub base_unit_id: Uuid,
    pub base_unit_name: String,
    pub track_lot: bool,
    pub track_expiry: bool,
    pub patient_linkable: bool,
    /// false = ปิดใช้งานแล้ว (ยังเบิกได้จนของหมด — ฟอร์มแสดงป้าย)
    pub is_active: bool,
    /// คงเหลือรวมทุกล็อต (หน่วยฐาน) รวมล็อตหมดอายุ — ยอดที่เบิกได้จริงดูจากพรีวิว
    pub on_hand: i64,
    /// หน่วยแปลง เรียงตาม factor
    pub conversions: Vec<UnitOption>,
}

/// ตัวเลือกของฟอร์มใบเบิก — รายการที่ยังมีของ, ปีงบที่ใช้งานอยู่, ปลายทางที่เคยกรอก
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueOptionsResponse {
    pub items: Vec<IssueItemOption>,
    pub budget_years: Vec<BudgetYearOption>,
    pub destinations: Vec<String>,
}
