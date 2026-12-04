//! helper ของเทสคลัง (ใบรับ/ใบเบิก) — ย้ายมาจาก tests/stock_receipts.rs ให้สองไฟล์ใช้ร่วม: fixture (ผู้ใช้ admin,
//! ปีงบ 2570 ที่ครอบวันนี้, หมวด/หน่วย/รายการสามแบบของการติดตาม), สร้างใบรับ, อ่านคงเหลือ และตรวจ Σ ledger = คงเหลือ

use chrono::{Datelike, Days, NaiveDate};
use my_his_backend::auth::CurrentUser;
use my_his_backend::item::service::{self as item_service, ConversionInput, ItemInput};
use my_his_backend::item_category::service::{self as category_service, CreateItemCategoryInput};
use my_his_backend::item_unit::service::{self as unit_service, CreateItemUnitInput};
use my_his_backend::stock::service::{self as stock, ReceiptInput, ReceiptLineInput};
use my_his_backend::stock::{ReceiptType, StockError};
use sqlx::PgPool;
use uuid::Uuid;

use super::admin;

/// ผู้ใช้ admin, ปีงบ 2570 ที่ครอบวันนี้, หน่วย เม็ด/กล่อง/ชิ้น และรายการสามแบบของการติดตาม
pub struct Fixture {
    pub actor: CurrentUser,
    pub today: NaiveDate,
    pub year: Uuid,
    pub supplies: Uuid,
    pub tablet: Uuid,
    pub boxed: Uuid,
    pub piece: Uuid,
    /// ติดตามล็อต + วันหมดอายุ (หมวดยา) หน่วยฐานเม็ด, 1 กล่อง = 100 เม็ด — ผูกผู้ป่วยได้ (`patient_linkable`)
    pub para: Uuid,
    /// ไม่ติดตาม (หมวดเวชภัณฑ์) หน่วยฐานชิ้น, 1 กล่อง = 50 ชิ้น — ผูกผู้ป่วยไม่ได้
    pub glove: Uuid,
    /// ติดตามล็อตอย่างเดียว (หมวดเวชภัณฑ์) หน่วยฐานชิ้น
    pub tube: Uuid,
}

pub async fn thai_today(pool: &PgPool) -> NaiveDate {
    sqlx::query_scalar("select (now() at time zone 'Asia/Bangkok')::date")
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn insert_budget_year(
    pool: &PgPool,
    user_id: i32,
    year: &str,
    start_date: NaiveDate,
    end_date: NaiveDate,
    is_active: bool,
) -> Uuid {
    sqlx::query_scalar(
        "insert into budget_year (year, start_date, end_date, is_active, created_by, updated_by)
         values ($1, $2, $3, $4, $5, $5) returning uuid",
    )
    .bind(year)
    .bind(start_date)
    .bind(end_date)
    .bind(is_active)
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub fn category(name: &str, tracked: bool, sort_order: i32) -> CreateItemCategoryInput<'_> {
    CreateItemCategoryInput {
        name,
        default_track_lot: tracked,
        default_track_expiry: tracked,
        default_patient_linkable: false,
        sort_order,
        is_active: true,
    }
}

pub fn item(name: &str, category_id: Uuid, base_unit_id: Uuid) -> ItemInput<'_> {
    ItemInput {
        name,
        category_id,
        base_unit_id,
        track_lot: None,
        track_expiry: None,
        patient_linkable: None,
        reorder_point: None,
        is_active: true,
        conversions: Vec::new(),
    }
}

pub async fn fixture(pool: &PgPool) -> Fixture {
    let actor = admin(pool).await;
    let today = thai_today(pool).await;
    let year = insert_budget_year(
        pool,
        actor.user.id.0,
        "2570",
        today - Days::new(30),
        today + Days::new(300),
        true,
    )
    .await;

    category_service::create(pool, &actor, category("ยา", true, 0))
        .await
        .unwrap();
    category_service::create(pool, &actor, category("เวชภัณฑ์", false, 1))
        .await
        .unwrap();
    for name in ["เม็ด", "กล่อง", "ชิ้น"] {
        unit_service::create(
            pool,
            &actor,
            CreateItemUnitInput {
                name,
                sort_order: 0,
                is_active: true,
            },
        )
        .await
        .unwrap();
    }
    let categories = category_service::list(pool, &actor).await.unwrap();
    let category_id = |name: &str| {
        categories
            .iter()
            .find(|c| c.name == name)
            .expect("category seeded")
            .public_id
    };
    let units = unit_service::list(pool, &actor).await.unwrap();
    let unit_id = |name: &str| {
        units
            .iter()
            .find(|u| u.name == name)
            .expect("unit seeded")
            .public_id
    };
    let (drug, supplies) = (category_id("ยา"), category_id("เวชภัณฑ์"));
    let (tablet, boxed, piece) = (unit_id("เม็ด"), unit_id("กล่อง"), unit_id("ชิ้น"));

    item_service::create(
        pool,
        &actor,
        ItemInput {
            patient_linkable: Some(true),
            conversions: vec![ConversionInput {
                unit_id: boxed,
                factor: 100,
            }],
            ..item("พาราเซตามอล", drug, tablet)
        },
    )
    .await
    .unwrap();
    item_service::create(
        pool,
        &actor,
        ItemInput {
            conversions: vec![ConversionInput {
                unit_id: boxed,
                factor: 50,
            }],
            ..item("ถุงมือ", supplies, piece)
        },
    )
    .await
    .unwrap();
    item_service::create(
        pool,
        &actor,
        ItemInput {
            track_lot: Some(true),
            track_expiry: Some(false),
            ..item("หลอดเก็บเลือด", supplies, piece)
        },
    )
    .await
    .unwrap();
    let items = item_service::list(pool, &actor).await.unwrap();
    let item_id = |name: &str| {
        items
            .iter()
            .find(|v| v.item.name == name)
            .expect("item seeded")
            .item
            .public_id
    };

    Fixture {
        today,
        year,
        supplies,
        tablet,
        boxed,
        piece,
        para: item_id("พาราเซตามอล"),
        glove: item_id("ถุงมือ"),
        tube: item_id("หลอดเก็บเลือด"),
        actor,
    }
}

/// บรรทัดใบรับของรายการที่ไม่ติดตามล็อต
pub fn line(item_id: Uuid, unit_id: Uuid, quantity: i32) -> ReceiptLineInput<'static> {
    ReceiptLineInput {
        item_id,
        unit_id,
        quantity,
        lot_no: None,
        expiry_date: None,
    }
}

/// บรรทัดใบรับที่มีเลขล็อต (+ วันหมดอายุถ้ารายการติดตาม)
pub fn lot_line(
    item_id: Uuid,
    unit_id: Uuid,
    quantity: i32,
    lot_no: &str,
    expiry_date: Option<NaiveDate>,
) -> ReceiptLineInput<'_> {
    ReceiptLineInput {
        item_id,
        unit_id,
        quantity,
        lot_no: Some(lot_no),
        expiry_date,
    }
}

/// ใบรับเข้าวันนี้ในปีงบ 2570 ไม่มีข้อความหัวใบ
pub fn receipt<'a>(f: &Fixture, lines: Vec<ReceiptLineInput<'a>>) -> ReceiptInput<'a> {
    ReceiptInput {
        receipt_type: ReceiptType::Receive,
        budget_year_id: f.year,
        received_on: f.today,
        source: None,
        ref_no: None,
        note: None,
        lines,
    }
}

/// รับเข้าในวันที่ `received_on` (ต้องอยู่ในปีงบ 2570 ของ fixture) — คืน uuid ของใบรับ
pub async fn receive(
    pool: &PgPool,
    f: &Fixture,
    received_on: NaiveDate,
    lines: Vec<ReceiptLineInput<'_>>,
) -> Uuid {
    stock::create(
        pool,
        &f.actor,
        ReceiptInput {
            received_on,
            ..receipt(f, lines)
        },
    )
    .await
    .unwrap()
    .public_id
}

pub fn validation_of<T: std::fmt::Debug>(result: Result<T, StockError>) -> String {
    match result {
        Err(StockError::Validation(message)) => message,
        other => panic!("expected validation error, got {other:?}"),
    }
}

pub fn conflict_of<T: std::fmt::Debug>(result: Result<T, StockError>) -> String {
    match result {
        Err(StockError::Conflict(message)) => message,
        other => panic!("expected conflict, got {other:?}"),
    }
}

/// คงเหลือรวมทุกล็อตของรายการ (หน่วยฐาน)
pub async fn on_hand(pool: &PgPool, item_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.qty_on_hand), 0)::bigint
         from stock_balance b
         join stock_lot l on l.id = b.lot_id
         join item i on i.id = l.item_id
         where i.uuid = $1",
    )
    .bind(item_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// คงเหลือของล็อตหนึ่งตามเลขล็อต (หน่วยฐาน)
pub async fn lot_on_hand(pool: &PgPool, item_id: Uuid, lot_no: &str) -> i32 {
    sqlx::query_scalar(
        "select b.qty_on_hand
         from stock_balance b
         join stock_lot l on l.id = b.lot_id
         join item i on i.id = l.item_id
         where i.uuid = $1 and l.lot_no = $2",
    )
    .bind(item_id)
    .bind(lot_no)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Σ qty_delta ของ ledger = qty_on_hand ทุกล็อต และทุกล็อตมีแถวคงเหลือ (เทสสำคัญที่สุดของคลัง)
pub async fn assert_ledger_matches_balance(pool: &PgPool) {
    let mismatched: i64 = sqlx::query_scalar(
        "select count(*) from stock_balance b
         where b.qty_on_hand <> coalesce((select sum(m.qty_delta) from stock_movement m
                                          where m.lot_id = b.lot_id), 0)",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(mismatched, 0, "ledger sum must equal stock_balance");
    let without_balance: i64 = sqlx::query_scalar(
        "select count(*) from stock_lot l
         where not exists (select 1 from stock_balance b where b.lot_id = l.id)",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(without_balance, 0, "every lot must have a balance row");
}

pub async fn movement_types(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("select movement_type from stock_movement order by id")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// วันที่แบบที่ snapshot ของ audit ใช้ (dd/mm/พ.ศ.)
pub fn thai_date(date: NaiveDate) -> String {
    format!("{}/{}", date.format("%d/%m"), date.year() + 543)
}
