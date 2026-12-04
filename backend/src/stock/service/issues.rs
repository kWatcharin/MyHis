//! ใบเบิกจ่าย (สิทธิ์ `stock_issue.*` — `delete` = ยกเลิกใบ, พรีวิวใช้ `create`): ตรวจปีงบ/วันที่เบิก, รายการ/หน่วย/จำนวน,
//! ผู้ป่วยที่ผูกต่อบรรทัด แล้วให้ repository ตัดคลังแบบ FEFO ในทรานแซกชันเดียว (docs/inventory-design.md ข้อ 6 "กฎใบเบิก")
//!
//! บันทึกแล้วตัดคลังทันที — แก้ได้แค่ปลายทาง/เลขอ้างอิง/หมายเหตุ บรรทัดผิด (รวมผูกผู้ป่วยผิด) ต้องยกเลิกทั้งใบแล้วเบิกใหม่
//!
//! บรรทัดที่ผูกผู้ป่วยต้องมี `patient.view` ด้วย และตรวจก่อนอย่างอื่น — คำตอบ "ไม่พบผู้ป่วย/ผู้ป่วยไม่ใช้งาน" บอกสถานะใน
//! ทะเบียน ผู้ที่ดูทะเบียนไม่ได้ต้องไม่รู้ (กฎเดียวกับ `lab_visit/service.rs::add_visits`) error ไม่อ้างชื่อ/HN/uuid ผู้ป่วย

use std::collections::HashMap;

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::{clean_optional, clean_required, conflict, require, validation, StockError};
use crate::auth::CurrentUser;
use crate::domain::{Action, ItemId, ItemUnitId, PatientId, Resource};
use crate::stock::fefo::{self, LineAllocation, LineRequest};
use crate::stock::repository::issues::{
    self, IssueCancelOutcome, IssueCreateOutcome, IssueHeaderOutcome, IssueHeaderWrite,
    IssueItemOptionRow, IssueLineRow, IssueLineWrite, IssueRow, IssueWrite,
};
use crate::stock::repository::{
    self, BudgetYearOptionRow, ConversionLookup, ConversionOptionRow, ItemLookup, RepositoryError,
};

/// บรรทัดต่อใบ — กันคำขอที่ส่งรายการมาไม่จำกัด (แบบใบรับ)
const MAX_LINES_PER_ISSUE: usize = 100;

/// จำนวนหน่วยฐานต่อบรรทัดสูงสุด — เพดานเดียวกับใบรับ
const MAX_BASE_QUANTITY: i32 = 10_000_000;

/// ตรงกับความยาวคอลัมน์ใน migration stock_issues
const MAX_DESTINATION_CHARS: usize = 200;
const MAX_REF_NO_CHARS: usize = 50;
const MAX_NOTE_CHARS: usize = 500;
const MAX_REASON_CHARS: usize = 500;

fn require_issue(actor: &CurrentUser, action: Action) -> Result<(), StockError> {
    require(actor, Resource::StockIssue, action)
}

/// บรรทัดที่ผู้ใช้กรอก (uuid ยังไม่ resolve) — จำนวนเป็นหน่วยที่เลือก, `patient_id` = uuid ของผู้ป่วย (None = ไม่ผูก)
#[derive(Debug)]
pub struct IssueLineInput {
    pub item_id: Uuid,
    pub unit_id: Uuid,
    pub quantity: i32,
    pub patient_id: Option<Uuid>,
}

#[derive(Debug)]
pub struct IssueInput<'a> {
    pub budget_year_id: Uuid,
    pub issued_on: NaiveDate,
    pub destination: &'a str,
    pub ref_no: Option<&'a str>,
    pub note: Option<&'a str>,
    pub lines: Vec<IssueLineInput>,
}

#[derive(Debug)]
pub struct CreatedIssue {
    pub public_id: Uuid,
    pub doc_no: String,
}

/// ข้อความหัวใบที่แก้ได้ — ทั้งสามช่องแทนที่ค่าเดิม (ปลายทางบังคับ, เลขอ้างอิง/หมายเหตุ ว่าง/None = ล้าง)
#[derive(Debug)]
pub struct IssueHeaderInput<'a> {
    pub destination: &'a str,
    pub ref_no: Option<&'a str>,
    pub note: Option<&'a str>,
}

fn clean_header(
    destination: &str,
    ref_no: Option<&str>,
    note: Option<&str>,
) -> Result<IssueHeaderWrite, StockError> {
    Ok(IssueHeaderWrite {
        destination: clean_required(destination, "destination", MAX_DESTINATION_CHARS)?,
        ref_no: clean_optional(ref_no, "ref no", MAX_REF_NO_CHARS)?,
        note: clean_optional(note, "note", MAX_NOTE_CHARS)?,
    })
}

fn check_line_count(count: usize) -> Result<(), StockError> {
    if count == 0 {
        return Err(validation("at least one line is required"));
    }
    if count > MAX_LINES_PER_ISSUE {
        return Err(validation("too many lines"));
    }
    Ok(())
}

/// บรรทัดที่ตรวจรายการ/หน่วย/จำนวนแล้ว (ยังไม่รวมผู้ป่วย)
#[derive(Debug)]
struct CheckedLine<'a> {
    item: &'a ItemLookup,
    unit_id: ItemUnitId,
    unit_factor: i32,
    quantity: i32,
    base_quantity: i32,
}

/// ตรวจบรรทัดหนึ่งกับรายการ/หน่วยแปลงที่ค้นมาแล้ว — รายการต้องไม่ถูกลบ (ปิดใช้งานแล้วเบิกได้จนของหมด)
fn check_line<'a>(
    item_id: Uuid,
    unit_id: Uuid,
    quantity: i32,
    items: &'a [ItemLookup],
    conversions: &[ConversionLookup],
) -> Result<CheckedLine<'a>, StockError> {
    let item = items
        .iter()
        .find(|item| item.public_id == item_id)
        .ok_or_else(|| validation("unknown item"))?;
    let (unit_id, unit_factor) = if unit_id == item.base_unit_public_id {
        (item.base_unit_id, 1)
    } else {
        let conversion = conversions
            .iter()
            .find(|c| c.item_id == item.id && c.unit_public_id == unit_id)
            .ok_or_else(|| validation("unit is not a unit of this item"))?;
        (conversion.unit_id, conversion.factor)
    };
    if quantity <= 0 {
        return Err(validation("quantity must be greater than 0"));
    }
    let base_quantity = quantity
        .checked_mul(unit_factor)
        .filter(|base| *base <= MAX_BASE_QUANTITY)
        .ok_or_else(|| validation("quantity is too large"))?;
    Ok(CheckedLine {
        item,
        unit_id,
        unit_factor,
        quantity,
        base_quantity,
    })
}

/// รายการ + หน่วยแปลงของทุกบรรทัด (ค้นครั้งเดียว ไม่ query ในลูป)
async fn lookup_items(
    pool: &PgPool,
    item_public_ids: &[Uuid],
) -> Result<(Vec<ItemLookup>, Vec<ConversionLookup>), StockError> {
    let items = repository::find_items(pool, item_public_ids).await?;
    let item_ids: Vec<i32> = items.iter().map(|item| item.id.0).collect();
    let conversions = repository::find_conversions(pool, &item_ids).await?;
    Ok((items, conversions))
}

/// ผู้ป่วยของบรรทัด: ผูกได้เฉพาะรายการ `patient_linkable` ผู้ป่วยต้องมีอยู่จริงและใช้งานอยู่
fn resolve_patient(
    patient_id: Option<Uuid>,
    item: &ItemLookup,
    patients: &HashMap<Uuid, issues::PatientLookup>,
) -> Result<Option<PatientId>, StockError> {
    let Some(patient_id) = patient_id else {
        return Ok(None);
    };
    if !item.patient_linkable {
        return Err(validation("item cannot be linked to a patient"));
    }
    let patient = patients
        .get(&patient_id)
        .ok_or_else(|| validation("unknown patient"))?;
    if !patient.is_active {
        return Err(validation("patient is inactive"));
    }
    Ok(Some(patient.id))
}

/// บันทึกใบเบิก (สิทธิ์ `stock_issue.create` + `patient.view` ถ้ามีบรรทัดผูกผู้ป่วย) — ของไม่พอ = ปฏิเสธทั้งใบ
/// พร้อม uuid ของรายการและยอดที่ยังเบิกได้ ณ วันที่เบิก
pub async fn create(
    pool: &PgPool,
    actor: &CurrentUser,
    input: IssueInput<'_>,
) -> Result<CreatedIssue, StockError> {
    require_issue(actor, Action::Create)?;
    if input.lines.iter().any(|line| line.patient_id.is_some())
        && !actor.can(Resource::Patient, Action::View)
    {
        return Err(StockError::Forbidden);
    }
    check_line_count(input.lines.len())?;
    let header = clean_header(input.destination, input.ref_no, input.note)?;

    let budget_year = repository::find_budget_year(pool, input.budget_year_id)
        .await?
        .ok_or_else(|| validation("unknown budget year"))?;
    if !budget_year.is_active {
        return Err(validation("budget year is inactive"));
    }
    if input.issued_on < budget_year.start_date || input.issued_on > budget_year.end_date {
        return Err(validation("issued date is outside the budget year"));
    }
    if input.issued_on > repository::thai_today(pool).await? {
        return Err(validation("issued date must not be in the future"));
    }

    let item_public_ids: Vec<Uuid> = input.lines.iter().map(|line| line.item_id).collect();
    let (items, conversions) = lookup_items(pool, &item_public_ids).await?;
    let mut patient_public_ids: Vec<Uuid> = input
        .lines
        .iter()
        .filter_map(|line| line.patient_id)
        .collect();
    patient_public_ids.sort_unstable();
    patient_public_ids.dedup();
    let patients: HashMap<Uuid, issues::PatientLookup> = if patient_public_ids.is_empty() {
        HashMap::new()
    } else {
        issues::find_patients(pool, &patient_public_ids)
            .await?
            .into_iter()
            .map(|patient| (patient.public_id, patient))
            .collect()
    };

    let mut lines: Vec<IssueLineWrite> = Vec::with_capacity(input.lines.len());
    for line in &input.lines {
        let checked = check_line(
            line.item_id,
            line.unit_id,
            line.quantity,
            &items,
            &conversions,
        )?;
        let patient_id = resolve_patient(line.patient_id, checked.item, &patients)?;
        if lines
            .iter()
            .any(|earlier| earlier.item_id == checked.item.id && earlier.patient_id == patient_id)
        {
            return Err(validation("duplicate item for the same patient"));
        }
        lines.push(IssueLineWrite {
            item_id: checked.item.id,
            base_unit_id: checked.item.base_unit_id,
            unit_id: checked.unit_id,
            unit_factor: checked.unit_factor,
            quantity: checked.quantity,
            base_quantity: checked.base_quantity,
            patient_id,
        });
    }

    let write = IssueWrite {
        budget_year_id: budget_year.id,
        budget_year: budget_year.year,
        issued_on: input.issued_on,
        header,
        lines,
    };
    match issues::insert_issue(pool, actor.user.id, &write).await? {
        IssueCreateOutcome::Created { public_id, doc_no } => Ok(CreatedIssue { public_id, doc_no }),
        IssueCreateOutcome::ItemChanged => {
            Err(conflict("item changed while saving, please try again"))
        }
        IssueCreateOutcome::InsufficientStock {
            line_index,
            available,
        } => {
            let item_id = item_public_ids
                .get(line_index)
                .copied()
                .ok_or(RepositoryError::InvalidValue("issue line index"))?;
            Err(StockError::InsufficientStock { item_id, available })
        }
    }
}

/// บรรทัดของพรีวิว — ไม่มีผู้ป่วย (การผูกผู้ป่วยไม่เปลี่ยนล็อตที่ถูกตัด)
#[derive(Debug)]
pub struct PreviewLineInput {
    pub item_id: Uuid,
    pub unit_id: Uuid,
    pub quantity: i32,
}

#[derive(Debug)]
pub struct PreviewInput {
    pub issued_on: NaiveDate,
    pub lines: Vec<PreviewLineInput>,
}

/// ล็อตที่ถูกตัด (หน่วยฐาน) — `lot_no` = None คือล็อตไม่ระบุ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LotTaken {
    pub lot_no: Option<String>,
    pub expiry_date: Option<NaiveDate>,
    pub quantity: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewLine {
    Taken(Vec<LotTaken>),
    /// ของไม่พอ — ยอดที่ยังเบิกได้ของรายการนั้น ณ บรรทัดนี้ (หน่วยฐาน)
    Short {
        available: i32,
    },
}

/// พรีวิวล็อตที่จะถูกตัดต่อบรรทัด (สิทธิ์ `stock_issue.create`) — ฟังก์ชัน FEFO ตัวเดียวกับตอนบันทึก อ่านอย่างเดียว ไม่ล็อก
/// ตรวจบรรทัดแบบตอนบันทึก (ยกเว้นผู้ป่วย) และไม่ตรวจปีงบ — บรรทัดที่ไม่พอไม่ทำให้พรีวิวล้ม
pub async fn preview(
    pool: &PgPool,
    actor: &CurrentUser,
    input: PreviewInput,
) -> Result<Vec<PreviewLine>, StockError> {
    require_issue(actor, Action::Create)?;
    check_line_count(input.lines.len())?;
    let item_public_ids: Vec<Uuid> = input.lines.iter().map(|line| line.item_id).collect();
    let (items, conversions) = lookup_items(pool, &item_public_ids).await?;
    let requests = input
        .lines
        .iter()
        .map(|line| {
            check_line(
                line.item_id,
                line.unit_id,
                line.quantity,
                &items,
                &conversions,
            )
            .map(|checked| LineRequest {
                item_id: checked.item.id,
                base_quantity: checked.base_quantity,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut item_ids: Vec<i32> = requests.iter().map(|r| r.item_id.0).collect();
    item_ids.sort_unstable();
    item_ids.dedup();
    let lots = issues::available_lots(pool, &item_ids).await?;
    Ok(fefo::allocate(&lots, &requests, input.issued_on)
        .into_iter()
        .map(|allocation| match allocation {
            LineAllocation::Taken(takes) => PreviewLine::Taken(
                takes
                    .iter()
                    .filter_map(|take| {
                        lots.iter()
                            .find(|lot| lot.lot_id == take.lot_id)
                            .map(|lot| LotTaken {
                                lot_no: lot.lot_no.clone(),
                                expiry_date: lot.expiry_date,
                                quantity: take.quantity,
                            })
                    })
                    .collect(),
            ),
            LineAllocation::Short { available } => PreviewLine::Short { available },
        })
        .collect())
}

pub async fn update_header(
    pool: &PgPool,
    actor: &CurrentUser,
    public_id: Uuid,
    input: IssueHeaderInput<'_>,
) -> Result<(), StockError> {
    require_issue(actor, Action::Update)?;
    let header = clean_header(input.destination, input.ref_no, input.note)?;
    let id = issues::find_issue_id(pool, public_id)
        .await?
        .ok_or(StockError::NotFound)?;
    match issues::update_issue_header(pool, actor.user.id, id, &header).await? {
        IssueHeaderOutcome::Updated => Ok(()),
        IssueHeaderOutcome::Cancelled => Err(conflict("issue is cancelled")),
    }
}

/// ยกเลิกใบเบิก (สิทธิ์ `stock_issue.delete`) — คืนของเข้าล็อตเดิมด้วย movement กลับรายการ ต้องมีเหตุผล
pub async fn cancel(
    pool: &PgPool,
    actor: &CurrentUser,
    public_id: Uuid,
    reason: &str,
) -> Result<(), StockError> {
    require_issue(actor, Action::Delete)?;
    let reason = clean_required(reason, "cancel reason", MAX_REASON_CHARS)?;
    let id = issues::find_issue_id(pool, public_id)
        .await?
        .ok_or(StockError::NotFound)?;
    match issues::cancel_issue(pool, actor.user.id, id, &reason).await? {
        IssueCancelOutcome::Cancelled => Ok(()),
        IssueCancelOutcome::AlreadyCancelled => Err(conflict("issue is already cancelled")),
        IssueCancelOutcome::ItemDeleted => Err(conflict("an item on this issue has been deleted")),
    }
}

pub async fn list(pool: &PgPool, actor: &CurrentUser) -> Result<Vec<IssueRow>, StockError> {
    require_issue(actor, Action::View)?;
    Ok(issues::fetch_issues(pool, None).await?)
}

/// บรรทัดหนึ่งพร้อมล็อตที่ถูกตัด (เรียงวันหมดอายุใกล้ก่อน)
#[derive(Debug)]
pub struct IssueLineView {
    pub line: IssueLineRow,
    pub lots: Vec<LotTaken>,
}

/// ใบเบิกหนึ่งใบพร้อมบรรทัด (เรียงตามลำดับที่กรอก) — ผู้ป่วยเป็น uuid เท่านั้น
#[derive(Debug)]
pub struct IssueView {
    pub issue: IssueRow,
    pub lines: Vec<IssueLineView>,
}

pub async fn get(
    pool: &PgPool,
    actor: &CurrentUser,
    public_id: Uuid,
) -> Result<IssueView, StockError> {
    require_issue(actor, Action::View)?;
    let issue = issues::fetch_issues(pool, Some(public_id))
        .await?
        .into_iter()
        .next()
        .ok_or(StockError::NotFound)?;
    let (lines, lots) = issues::issue_lines(pool, issue.id).await?;
    let mut lots_by_line: HashMap<Uuid, Vec<LotTaken>> = HashMap::new();
    for lot in lots {
        lots_by_line
            .entry(lot.line_public_id)
            .or_default()
            .push(LotTaken {
                lot_no: lot.lot_no,
                expiry_date: lot.expiry_date,
                quantity: lot.quantity,
            });
    }
    Ok(IssueView {
        issue,
        lines: lines
            .into_iter()
            .map(|line| IssueLineView {
                lots: lots_by_line.remove(&line.public_id).unwrap_or_default(),
                line,
            })
            .collect(),
    })
}

/// รายการที่เบิกได้หนึ่งรายการพร้อมหน่วยแปลง (เรียงตาม factor)
#[derive(Debug)]
pub struct IssueItemOptionView {
    pub item: IssueItemOptionRow,
    pub conversions: Vec<ConversionOptionRow>,
}

#[derive(Debug)]
pub struct IssueOptionsView {
    pub items: Vec<IssueItemOptionView>,
    pub budget_years: Vec<BudgetYearOptionRow>,
    pub destinations: Vec<String>,
}

/// ตัวเลือกของฟอร์มใบเบิก: รายการที่ยังมีของ (รวมที่ปิดใช้งาน) + คงเหลือรวม, ปีงบที่ใช้งานอยู่, ปลายทางที่เคยกรอก
/// — สิทธิ์ดูใบเบิกพอ (ไม่ต้องมีสิทธิ์หน้าตั้งค่ารายการ)
pub async fn options(pool: &PgPool, actor: &CurrentUser) -> Result<IssueOptionsView, StockError> {
    require_issue(actor, Action::View)?;
    let options = issues::list_issue_options(pool).await?;
    let mut by_item: HashMap<ItemId, Vec<ConversionOptionRow>> = HashMap::new();
    for conversion in options.conversions {
        by_item
            .entry(conversion.item_id)
            .or_default()
            .push(conversion);
    }
    Ok(IssueOptionsView {
        items: options
            .items
            .into_iter()
            .map(|item| IssueItemOptionView {
                conversions: by_item.remove(&item.id).unwrap_or_default(),
                item,
            })
            .collect(),
        budget_years: options.budget_years,
        destinations: options.destinations,
    })
}
