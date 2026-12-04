//! query ของใบเบิก (stock_issue + stock_issue_line) — บันทึกแล้วตัดคลังทันทีแบบ FEFO, แก้ได้แค่ข้อความหัวใบ,
//! ยกเลิก = ลง movement กลับรายการคืนเข้าล็อตเดิม (ไม่ลบแถว) ทุกการเขียนเขียน `audit_log` ในทรานแซกชันเดียวกัน
//!
//! ลำดับการล็อก (เดียวกับใบรับ กัน deadlock): แถว item ของทุกบรรทัด (เรียงตาม id) → แถวคงเหลือ (เรียงตาม lot_id)
//! แล้วจึงเลือกล็อตด้วย `fefo::allocate` — ฟังก์ชันเดียวกับพรีวิว (ที่อ่านคงเหลือแบบไม่ล็อก)
//!
//! ข้อมูลผู้ป่วย: บรรทัดเก็บแค่ `patient_id` ภายใน ส่งออกเป็น uuid — snapshot ของ audit เขียนแค่ "· ผูกผู้ป่วย"
//! (ไม่มีชื่อ/HN/uuid ของผู้ป่วย) และ error ไม่อ้างผู้ป่วย

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::ledger::{self, MovementType};
use super::{BudgetYearOptionRow, ConversionOptionRow, RepositoryError};
use crate::domain::{
    changes, BudgetYearId, ItemId, ItemUnitId, PatientId, StockIssueId, StockLotId, UserId,
};
use crate::stock::fefo::{self, LineAllocation, LineRequest, LotStock, Take};

/// ข้อความหัวใบที่แก้ได้ (trim แล้ว — ปลายทางบังคับ ส่วนที่เหลือค่าว่าง = None)
#[derive(Debug)]
pub struct IssueHeaderWrite {
    pub destination: String,
    pub ref_no: Option<String>,
    pub note: Option<String>,
}

/// บรรทัดที่ service ตรวจและ resolve id แล้ว — `base_unit_id`/`unit_factor` คือค่าที่ตรวจไว้ ตรวจซ้ำหลังล็อกแถว item
#[derive(Debug)]
pub struct IssueLineWrite {
    pub item_id: ItemId,
    pub base_unit_id: ItemUnitId,
    pub unit_id: ItemUnitId,
    /// หน่วยฐานต่อ 1 หน่วยที่กรอก (หน่วยฐาน = 1)
    pub unit_factor: i32,
    pub quantity: i32,
    /// quantity × unit_factor (service ตรวจเพดานแล้ว) — ตรงกับคอลัมน์ generated ของบรรทัด
    pub base_quantity: i32,
    /// None = ไม่ผูกผู้ป่วย
    pub patient_id: Option<PatientId>,
}

#[derive(Debug)]
pub struct IssueWrite {
    pub budget_year_id: BudgetYearId,
    /// ปีงบ (พ.ศ.) สำหรับเลขที่ใบ
    pub budget_year: String,
    pub issued_on: NaiveDate,
    pub header: IssueHeaderWrite,
    pub lines: Vec<IssueLineWrite>,
}

#[derive(Debug)]
pub enum IssueCreateOutcome {
    Created {
        public_id: Uuid,
        doc_no: String,
    },
    /// รายการ/หน่วยแปลงถูกแก้หรือลบระหว่างตรวจกับบันทึก (ไม่ได้บันทึกอะไร)
    ItemChanged,
    /// ของไม่พอ ณ วันที่เบิกที่บรรทัด `line_index` (ลำดับใน `lines`) — ไม่ได้บันทึกอะไร เลขที่ใบ rollback ด้วย
    InsufficientStock {
        line_index: usize,
        available: i32,
    },
}

/// คำขอเบิกต่อบรรทัดสำหรับ FEFO (ตามลำดับบรรทัด)
fn line_requests(lines: &[IssueLineWrite]) -> Vec<LineRequest> {
    lines
        .iter()
        .map(|line| LineRequest {
            item_id: line.item_id,
            base_quantity: line.base_quantity,
        })
        .collect()
}

/// id ของรายการในบรรทัด เรียงและไม่ซ้ำ (ลำดับการล็อก)
fn sorted_item_ids(item_ids: impl Iterator<Item = ItemId>) -> Vec<i32> {
    let mut ids: Vec<i32> = item_ids.map(|id| id.0).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// ล็อกรายการ → ล็อกคงเหลือ → เลือกล็อต FEFO → รันเลขที่ใบ → หัวใบ → ต่อบรรทัด: บรรทัด → movement ล็อตละแถว →
/// คงเหลือ → audit ในทรานแซกชันเดียว ผลที่ไม่ใช่ `Created` = ทรานแซกชันถูกทิ้ง (ไม่มีเลขโดด)
pub async fn insert_issue(
    pool: &PgPool,
    actor: UserId,
    w: &IssueWrite,
) -> Result<IssueCreateOutcome, RepositoryError> {
    let mut tx = pool.begin().await?;
    if !lock_issue_items_unchanged(&mut tx, &w.lines).await? {
        return Ok(IssueCreateOutcome::ItemChanged);
    }
    let item_ids = sorted_item_ids(w.lines.iter().map(|line| line.item_id));
    let lots = ledger::lock_item_lots_with_stock(&mut tx, &item_ids).await?;

    let mut takes_per_line: Vec<Vec<Take>> = Vec::with_capacity(w.lines.len());
    for (line_index, allocation) in fefo::allocate(&lots, &line_requests(&w.lines), w.issued_on)
        .into_iter()
        .enumerate()
    {
        match allocation {
            LineAllocation::Taken(takes) => takes_per_line.push(takes),
            LineAllocation::Short { available } => {
                return Ok(IssueCreateOutcome::InsufficientStock {
                    line_index,
                    available,
                })
            }
        }
    }

    let last_no = sqlx::query_scalar!(
        "insert into stock_doc_counter (doc_type, budget_year_id, last_no)
         values ('issue', $1, 1)
         on conflict (doc_type, budget_year_id)
         do update set last_no = stock_doc_counter.last_no + 1
         returning last_no as \"last_no!\"",
        w.budget_year_id.0
    )
    .fetch_one(&mut *tx)
    .await?;
    let doc_no = format!("WD{}-{last_no:04}", w.budget_year);

    let issue = sqlx::query!(
        r#"insert into stock_issue
             (doc_no, budget_year_id, issued_on, destination, ref_no, note, created_by, updated_by)
           values ($1, $2, $3, $4, $5, $6, $7, $7)
           returning id as "id: StockIssueId", uuid"#,
        doc_no,
        w.budget_year_id.0,
        w.issued_on,
        w.header.destination,
        w.header.ref_no,
        w.header.note,
        actor.0
    )
    .fetch_one(&mut *tx)
    .await?;

    for (sort_order, (line, takes)) in (0_i32..).zip(w.lines.iter().zip(&takes_per_line)) {
        let line_id = sqlx::query_scalar!(
            "insert into stock_issue_line
               (issue_id, item_id, unit_id, unit_factor, quantity, patient_id, sort_order, created_by)
             values ($1, $2, $3, $4, $5, $6, $7, $8)
             returning id",
            issue.id.0,
            line.item_id.0,
            line.unit_id.0,
            line.unit_factor,
            line.quantity,
            line.patient_id.map(|id| id.0),
            sort_order,
            actor.0
        )
        .fetch_one(&mut *tx)
        .await?;
        for take in takes {
            ledger::insert_issue_movement(
                &mut tx,
                actor,
                take.lot_id,
                MovementType::Issue,
                -take.quantity,
                line_id,
                None,
            )
            .await?;
            ledger::add_to_balance(&mut tx, take.lot_id, -take.quantity).await?;
        }
    }

    let after = snapshot(&mut tx, issue.id).await?;
    insert_audit(
        &mut tx,
        actor,
        "stock_issue_created",
        issue.id,
        Some(changes::created(after)),
    )
    .await?;
    tx.commit().await?;
    Ok(IssueCreateOutcome::Created {
        public_id: issue.uuid,
        doc_no,
    })
}

/// ล็อกแถว item ของทุกบรรทัด (เรียงตาม id) แล้วตรวจซ้ำว่ารายการยังไม่ถูกลบ หน่วยฐาน/factor ยังตรง และบรรทัดที่ผูกผู้ป่วย
/// รายการยังผูกได้ — ไม่ตรวจ `is_active` (รายการที่ปิดใช้งานแล้วเบิกได้จนของหมด)
async fn lock_issue_items_unchanged(
    tx: &mut Transaction<'_, Postgres>,
    lines: &[IssueLineWrite],
) -> Result<bool, RepositoryError> {
    let item_ids = sorted_item_ids(lines.iter().map(|line| line.item_id));
    let items = sqlx::query!(
        r#"select id as "id: ItemId", base_unit_id as "base_unit_id: ItemUnitId", patient_linkable,
                  deleted_at is null as "present!"
           from item
           where id = any($1)
           order by id
           for update"#,
        &item_ids
    )
    .fetch_all(&mut **tx)
    .await?;
    let factors = sqlx::query!(
        r#"select item_id as "item_id: ItemId", unit_id as "unit_id: ItemUnitId", factor
           from item_unit_conversion
           where item_id = any($1) and deleted_at is null"#,
        &item_ids
    )
    .fetch_all(&mut **tx)
    .await?;

    Ok(lines.iter().all(|line| {
        let item_ok = items.iter().any(|item| {
            item.id == line.item_id
                && item.present
                && item.base_unit_id == line.base_unit_id
                && (line.patient_id.is_none() || item.patient_linkable)
        });
        let factor_ok = if line.unit_id == line.base_unit_id {
            line.unit_factor == 1
        } else {
            factors.iter().any(|f| {
                f.item_id == line.item_id
                    && f.unit_id == line.unit_id
                    && f.factor == line.unit_factor
            })
        };
        item_ok && factor_ok
    }))
}

/// คงเหลือของล็อตที่มีของของรายการเหล่านี้ **ไม่ล็อก** — สำหรับพรีวิว (ผลอาจเปลี่ยนก่อนบันทึก ตอนบันทึกเลือกใหม่หลังล็อก)
pub async fn available_lots(
    pool: &PgPool,
    item_ids: &[i32],
) -> Result<Vec<LotStock>, RepositoryError> {
    let rows = sqlx::query_as!(
        LotStock,
        r#"select l.id as "lot_id: StockLotId", l.item_id as "item_id: ItemId", l.lot_no,
                  l.expiry_date, b.qty_on_hand
           from stock_balance b
           join stock_lot l on l.id = b.lot_id
           where l.item_id = any($1) and b.qty_on_hand > 0"#,
        item_ids
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// ผู้ป่วยที่ยังไม่ถูกลบ — ตัวที่ไม่พบจะไม่อยู่ในผลลัพธ์ (แบบ `lab_visit/repository.rs::find_patients` แต่อยู่ในโมดูลนี้
/// เพราะโมดูลฟีเจอร์ไม่เรียกกันเอง) อ่านแค่ id/uuid/สถานะ ไม่แตะคอลัมน์ที่เข้ารหัส
#[derive(Debug, Clone, Copy)]
pub struct PatientLookup {
    pub id: PatientId,
    pub public_id: Uuid,
    pub is_active: bool,
}

pub async fn find_patients(
    pool: &PgPool,
    public_ids: &[Uuid],
) -> Result<Vec<PatientLookup>, RepositoryError> {
    let rows = sqlx::query_as!(
        PatientLookup,
        r#"select id as "id: PatientId", uuid as public_id, is_active
           from patient
           where uuid = any($1) and deleted_at is null"#,
        public_ids
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find_issue_id(
    pool: &PgPool,
    public_id: Uuid,
) -> Result<Option<StockIssueId>, RepositoryError> {
    let id = sqlx::query_scalar!(
        r#"select id as "id: StockIssueId" from stock_issue where uuid = $1"#,
        public_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(id)
}

#[derive(Debug)]
pub enum IssueHeaderOutcome {
    Updated,
    /// ใบที่ยกเลิกแล้วแก้ไม่ได้
    Cancelled,
}

/// แก้ข้อความหัวใบ (ปลายทาง/เลขอ้างอิง/หมายเหตุ) + audit — บรรทัด/วันที่แก้ไม่ได้ (ผิด = ยกเลิกแล้วเบิกใหม่)
pub async fn update_issue_header(
    pool: &PgPool,
    actor: UserId,
    id: StockIssueId,
    h: &IssueHeaderWrite,
) -> Result<IssueHeaderOutcome, RepositoryError> {
    let mut tx = pool.begin().await?;
    let before = snapshot(&mut tx, id).await?;
    if is_cancelled(&mut tx, id).await? {
        return Ok(IssueHeaderOutcome::Cancelled);
    }
    sqlx::query!(
        "update stock_issue
         set destination = $3, ref_no = $4, note = $5, updated_by = $2, updated_at = now()
         where id = $1",
        id.0,
        actor.0,
        h.destination,
        h.ref_no,
        h.note
    )
    .execute(&mut *tx)
    .await?;
    let after = snapshot(&mut tx, id).await?;
    let details = changes::updated(&before, &after);
    insert_audit(&mut tx, actor, "stock_issue_updated", id, Some(details)).await?;
    tx.commit().await?;
    Ok(IssueHeaderOutcome::Updated)
}

#[derive(Debug)]
pub enum IssueCancelOutcome {
    Cancelled,
    AlreadyCancelled,
    /// รายการในใบถูกลบไปแล้ว (ลบได้ตอนคงเหลือ 0) — คืนของเข้ารายการที่ลบแล้วไม่ได้
    ItemDeleted,
}

/// ยกเลิกใบเบิก: ล็อกรายการ → ล็อกคงเหลือ → movement กลับรายการ (บวก) คืนเข้าล็อตเดิมทุกแถว → ตั้ง cancelled_* → audit
/// ไม่ต้องตรวจคงเหลือ (คืนของไม่มีทางติดลบ) ล็อตหมดอายุ/รายการปิดใช้งานก็คืนได้
pub async fn cancel_issue(
    pool: &PgPool,
    actor: UserId,
    id: StockIssueId,
    reason: &str,
) -> Result<IssueCancelOutcome, RepositoryError> {
    let mut tx = pool.begin().await?;
    let before = snapshot(&mut tx, id).await?;
    if is_cancelled(&mut tx, id).await? {
        return Ok(IssueCancelOutcome::AlreadyCancelled);
    }

    // ล็อกแถว item ก่อนคงเหลือ — ลำดับเดียวกับการเบิก/รับเข้า (และกันลบรายการแทรกระหว่างคืนของ)
    let items = sqlx::query!(
        r#"select deleted_at is null as "present!"
           from item
           where id in (select item_id from stock_issue_line where issue_id = $1)
           order by id
           for update"#,
        id.0
    )
    .fetch_all(&mut *tx)
    .await?;
    if items.iter().any(|item| !item.present) {
        return Ok(IssueCancelOutcome::ItemDeleted);
    }

    let movements = sqlx::query!(
        r#"select m.id, m.lot_id as "lot_id: StockLotId", m.qty_delta,
                  m.issue_line_id as "issue_line_id!"
           from stock_movement m
           join stock_issue_line il on il.id = m.issue_line_id
           where il.issue_id = $1 and m.movement_type = 'issue'
           order by m.lot_id, m.id"#,
        id.0
    )
    .fetch_all(&mut *tx)
    .await?;
    let lot_ids: Vec<i32> = movements.iter().map(|m| m.lot_id.0).collect();
    ledger::lock_balances(&mut tx, &lot_ids).await?;

    for m in &movements {
        ledger::insert_issue_movement(
            &mut tx,
            actor,
            m.lot_id,
            MovementType::Reversal,
            -m.qty_delta,
            m.issue_line_id,
            Some(m.id),
        )
        .await?;
        ledger::add_to_balance(&mut tx, m.lot_id, -m.qty_delta).await?;
    }
    sqlx::query!(
        "update stock_issue
         set cancelled_by = $2, cancelled_at = now(), cancel_reason = $3,
             updated_by = $2, updated_at = now()
         where id = $1",
        id.0,
        actor.0,
        reason
    )
    .execute(&mut *tx)
    .await?;
    let after = snapshot(&mut tx, id).await?;
    let details = changes::updated(&before, &after);
    insert_audit(&mut tx, actor, "stock_issue_cancelled", id, Some(details)).await?;
    tx.commit().await?;
    Ok(IssueCancelOutcome::Cancelled)
}

async fn is_cancelled(
    tx: &mut Transaction<'_, Postgres>,
    id: StockIssueId,
) -> Result<bool, RepositoryError> {
    let cancelled = sqlx::query_scalar!(
        r#"select cancelled_at is not null as "cancelled!" from stock_issue where id = $1"#,
        id.0
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(cancelled)
}

/// หัวใบเบิกหนึ่งใบ + จำนวนบรรทัด + มีบรรทัดผูกผู้ป่วยไหม + ชื่อผู้บันทึก/ผู้ยกเลิก
#[derive(Debug, Clone)]
pub struct IssueRow {
    pub id: StockIssueId,
    /// uuid ของแถว — id ที่ API เห็น
    pub public_id: Uuid,
    pub doc_no: String,
    pub budget_year_public_id: Uuid,
    pub budget_year: String,
    pub issued_on: NaiveDate,
    pub destination: String,
    pub ref_no: Option<String>,
    pub note: Option<String>,
    pub line_count: i64,
    pub has_patient: bool,
    pub created_by_name: String,
    pub created_at: DateTime<Utc>,
    pub cancelled_by_name: Option<String>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub cancel_reason: Option<String>,
}

/// ใบเบิกทุกใบ (`public_id` = None) หรือใบเดียว เรียงวันที่เบิกใหม่→เก่า
pub async fn fetch_issues(
    pool: &PgPool,
    public_id: Option<Uuid>,
) -> Result<Vec<IssueRow>, RepositoryError> {
    let rows = sqlx::query_as!(
        IssueRow,
        r#"select s.id as "id: StockIssueId", s.uuid as public_id, s.doc_no,
                  b.uuid as budget_year_public_id, b.year as budget_year, s.issued_on, s.destination,
                  s.ref_no, s.note,
                  (select count(*) from stock_issue_line l where l.issue_id = s.id) as "line_count!",
                  exists (select 1 from stock_issue_line l
                          where l.issue_id = s.id and l.patient_id is not null) as "has_patient!",
                  cu.display_name as created_by_name, s.created_at,
                  xu.display_name as "cancelled_by_name?", s.cancelled_at, s.cancel_reason
           from stock_issue s
           join budget_year b on b.id = s.budget_year_id
           join users cu on cu.id = s.created_by
           left join users xu on xu.id = s.cancelled_by
           where $1::uuid is null or s.uuid = $1
           order by s.issued_on desc, s.id desc"#,
        public_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// บรรทัดหนึ่งของใบเบิก — รายการ/หน่วยเป็นชื่อแล้ว ผู้ป่วยเป็น uuid (ผู้ป่วยที่ถูกลบหลังเบิกยังคืน uuid เดิม)
#[derive(Debug, Clone)]
pub struct IssueLineRow {
    pub public_id: Uuid,
    pub item_public_id: Uuid,
    pub item_name: String,
    pub unit_name: String,
    pub unit_factor: i32,
    pub quantity: i32,
    pub base_quantity: i32,
    pub base_unit_name: String,
    pub patient_public_id: Option<Uuid>,
}

/// ล็อตที่บรรทัดหนึ่งตัดไป (หน่วยฐาน บวก) — จาก movement `issue` ของบรรทัด
#[derive(Debug, Clone)]
pub struct IssueLotRow {
    pub line_public_id: Uuid,
    pub lot_no: Option<String>,
    pub expiry_date: Option<NaiveDate>,
    pub quantity: i32,
}

/// บรรทัดของใบ (เรียงตามลำดับที่กรอก) + ล็อตที่ถูกตัดของทุกบรรทัด (เรียงวันหมดอายุใกล้ก่อนแบบ FEFO)
pub async fn issue_lines(
    pool: &PgPool,
    id: StockIssueId,
) -> Result<(Vec<IssueLineRow>, Vec<IssueLotRow>), RepositoryError> {
    let lines = sqlx::query_as!(
        IssueLineRow,
        r#"select l.uuid as public_id, i.uuid as item_public_id, i.name as item_name,
                  u.name as unit_name, l.unit_factor, l.quantity, l.base_quantity,
                  bu.name as base_unit_name, p.uuid as "patient_public_id?"
           from stock_issue_line l
           join item i on i.id = l.item_id
           join item_unit u on u.id = l.unit_id
           join item_unit bu on bu.id = i.base_unit_id
           left join patient p on p.id = l.patient_id
           where l.issue_id = $1
           order by l.sort_order, l.id"#,
        id.0
    )
    .fetch_all(pool);
    let lots = sqlx::query_as!(
        IssueLotRow,
        r#"select l.uuid as line_public_id, sl.lot_no, sl.expiry_date, -m.qty_delta as "quantity!"
           from stock_movement m
           join stock_issue_line l on l.id = m.issue_line_id
           join stock_lot sl on sl.id = m.lot_id
           where l.issue_id = $1 and m.movement_type = 'issue'
           order by l.sort_order, l.id, sl.expiry_date nulls last, sl.id"#,
        id.0
    )
    .fetch_all(pool);
    Ok(tokio::try_join!(lines, lots)?)
}

/// รายการที่ยังไม่ถูกลบและยังมีของ (ใช้งานอยู่หรือปิดใช้งาน) สำหรับฟอร์มใบเบิก — `on_hand` รวมทุกล็อต รวมล็อตหมดอายุ
/// (ยอดที่เบิกได้จริง ณ วันที่เบิกดูจากพรีวิว) id ภายในใช้จับคู่หน่วยแปลง ไม่ออก API
#[derive(Debug, Clone)]
pub struct IssueItemOptionRow {
    pub id: ItemId,
    pub public_id: Uuid,
    pub name: String,
    pub category_name: String,
    pub base_unit_public_id: Uuid,
    pub base_unit_name: String,
    pub track_lot: bool,
    pub track_expiry: bool,
    pub patient_linkable: bool,
    pub is_active: bool,
    pub on_hand: i64,
}

#[derive(Debug)]
pub struct IssueOptions {
    pub items: Vec<IssueItemOptionRow>,
    pub conversions: Vec<ConversionOptionRow>,
    pub budget_years: Vec<BudgetYearOptionRow>,
    /// ปลายทางที่เคยกรอก (ใช้ล่าสุดก่อน) — ฟอร์มเสนอให้เลือกเพื่อสะกดตรงกัน
    pub destinations: Vec<String>,
}

/// ปลายทางที่เสนอในฟอร์มสูงสุดกี่ค่า
const MAX_DESTINATION_OPTIONS: i64 = 50;

pub async fn list_issue_options(pool: &PgPool) -> Result<IssueOptions, RepositoryError> {
    let items = sqlx::query_as!(
        IssueItemOptionRow,
        r#"select i.id as "id: ItemId", i.uuid as public_id, i.name, c.name as category_name,
                  u.uuid as base_unit_public_id, u.name as base_unit_name, i.track_lot, i.track_expiry,
                  i.patient_linkable, i.is_active, s.on_hand as "on_hand!"
           from item i
           join item_category c on c.id = i.category_id
           join item_unit u on u.id = i.base_unit_id
           join (select sl.item_id, sum(b.qty_on_hand)::bigint as on_hand
                 from stock_lot sl
                 join stock_balance b on b.lot_id = sl.id
                 group by sl.item_id
                 having sum(b.qty_on_hand) > 0) s on s.item_id = i.id
           where i.deleted_at is null
           order by c.sort_order, c.name, i.name"#
    )
    .fetch_all(pool);
    let conversions = sqlx::query_as!(
        ConversionOptionRow,
        r#"select cv.item_id as "item_id: ItemId", u.uuid as unit_public_id, u.name as unit_name,
                  cv.factor
           from item_unit_conversion cv
           join item i on i.id = cv.item_id
           join item_unit u on u.id = cv.unit_id
           where cv.deleted_at is null and i.deleted_at is null
           order by cv.item_id, cv.factor, u.name"#
    )
    .fetch_all(pool);
    let budget_years = sqlx::query_as!(
        BudgetYearOptionRow,
        r#"select uuid as public_id, year, start_date, end_date
           from budget_year
           where deleted_at is null and is_active
           order by start_date desc"#
    )
    .fetch_all(pool);
    let destinations = sqlx::query_scalar!(
        r#"select destination as "destination!"
           from stock_issue
           group by destination
           order by max(created_at) desc
           limit $1"#,
        MAX_DESTINATION_OPTIONS
    )
    .fetch_all(pool);
    let (items, conversions, budget_years, destinations) =
        tokio::try_join!(items, conversions, budget_years, destinations)?;
    Ok(IssueOptions {
        items,
        conversions,
        budget_years,
        destinations,
    })
}

/// audit ของใบเบิก (หน้า "ประวัติการใช้งาน") — target_id = uuid ของใบ ชื่อรายการ = เลขที่ใบ (join ตอนแสดงผล)
async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: UserId,
    action: &str,
    id: StockIssueId,
    details: Option<Value>,
) -> Result<(), RepositoryError> {
    sqlx::query!(
        "insert into audit_log (actor_user_id, action, target_type, target_id, metadata)
         select $1, $2, 'stock_issue', uuid::text, $4 from stock_issue where id = $3",
        actor.0,
        action,
        id.0,
        details
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// ค่าของใบสำหรับรายละเอียดในประวัติการใช้งาน — บรรทัดเป็นข้อความ เช่น
/// "พาราเซตามอล · 3 กล่อง (= 300 เม็ด) · ผูกผู้ป่วย" (ไม่มีชื่อ/HN/uuid ของผู้ป่วย — แค่บอกว่าผูก)
/// ล็อกแถวใบไว้จนจบทรานแซกชัน ไม่พบแถว = null
async fn snapshot(
    tx: &mut Transaction<'_, Postgres>,
    id: StockIssueId,
) -> Result<Value, RepositoryError> {
    let row = sqlx::query_scalar!(
        r#"select jsonb_build_object(
                  'doc_no', s.doc_no,
                  'budget_year', b.year,
                  'issued_on', s.issued_on,
                  'destination', s.destination, 'ref_no', s.ref_no, 'note', s.note,
                  'lines', coalesce((
                      select jsonb_agg(
                          i.name
                          || ' · ' || l.quantity || ' ' || u.name
                          || case when l.unit_factor > 1
                                  then ' (= ' || l.base_quantity || ' ' || bu.name || ')' else '' end
                          || case when l.patient_id is not null then ' · ผูกผู้ป่วย' else '' end
                          order by l.sort_order, l.id)
                      from stock_issue_line l
                      join item i on i.id = l.item_id
                      join item_unit u on u.id = l.unit_id
                      join item_unit bu on bu.id = i.base_unit_id
                      where l.issue_id = s.id
                  ), '[]'::jsonb),
                  'cancel_reason', s.cancel_reason
              ) as "snapshot!"
           from stock_issue s
           join budget_year b on b.id = s.budget_year_id
           where s.id = $1
           for update of s"#,
        id.0
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.unwrap_or(Value::Null))
}
