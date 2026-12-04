//! ค้นข้อมูล master ที่เอกสารคลังทุกชนิดใช้ตรวจคำขอ (ปีงบ, รายการ, หน่วยแปลง) — อ่านตารางของโมดูลอื่นตรง ๆ
//! ไม่เรียก service ข้ามโมดูล (ดูหัว `repository/mod.rs`) ผลเป็นค่าก่อนล็อก: เอกสารตรวจซ้ำหลังล็อกแถว item ในทรานแซกชัน

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::RepositoryError;
use crate::domain::{BudgetYearId, ItemId, ItemUnitId};

/// ปีงบที่ยังไม่ถูกลบ — service ตรวจสถานะและช่วงวัน
#[derive(Debug)]
pub struct BudgetYearLookup {
    pub id: BudgetYearId,
    pub year: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub is_active: bool,
}

pub async fn find_budget_year(
    pool: &PgPool,
    public_id: Uuid,
) -> Result<Option<BudgetYearLookup>, RepositoryError> {
    let row = sqlx::query_as!(
        BudgetYearLookup,
        r#"select id as "id: BudgetYearId", year, start_date, end_date, is_active
           from budget_year
           where uuid = $1 and deleted_at is null"#,
        public_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// รายการที่ยังไม่ถูกลบ พร้อมธงติดตามและหน่วยฐาน — ตัวที่ไม่พบจะไม่อยู่ในผลลัพธ์
#[derive(Debug)]
pub struct ItemLookup {
    pub id: ItemId,
    pub public_id: Uuid,
    pub is_active: bool,
    pub track_lot: bool,
    pub track_expiry: bool,
    pub patient_linkable: bool,
    pub base_unit_id: ItemUnitId,
    pub base_unit_public_id: Uuid,
}

pub async fn find_items(
    pool: &PgPool,
    public_ids: &[Uuid],
) -> Result<Vec<ItemLookup>, RepositoryError> {
    let rows = sqlx::query_as!(
        ItemLookup,
        r#"select i.id as "id: ItemId", i.uuid as public_id, i.is_active, i.track_lot, i.track_expiry,
                  i.patient_linkable,
                  i.base_unit_id as "base_unit_id: ItemUnitId", u.uuid as base_unit_public_id
           from item i
           join item_unit u on u.id = i.base_unit_id
           where i.uuid = any($1) and i.deleted_at is null"#,
        public_ids
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// หน่วยแปลงที่ยังไม่ถูกลบของรายการ (factor ปัจจุบัน — เก็บลงบรรทัดใบรับ/ใบเบิก)
#[derive(Debug)]
pub struct ConversionLookup {
    pub item_id: ItemId,
    pub unit_id: ItemUnitId,
    pub unit_public_id: Uuid,
    pub factor: i32,
}

pub async fn find_conversions(
    pool: &PgPool,
    item_ids: &[i32],
) -> Result<Vec<ConversionLookup>, RepositoryError> {
    let rows = sqlx::query_as!(
        ConversionLookup,
        r#"select cv.item_id as "item_id: ItemId", cv.unit_id as "unit_id: ItemUnitId",
                  u.uuid as unit_public_id, cv.factor
           from item_unit_conversion cv
           join item_unit u on u.id = cv.unit_id
           where cv.item_id = any($1) and cv.deleted_at is null"#,
        item_ids
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
