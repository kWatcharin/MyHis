//! เทสของใบเบิกจ่าย (docs/inventory-design.md ข้อ 10 "เทสของใบเบิก"): กฎใน DB ของ ledger ฝั่งเบิก, เพจที่ seed,
//! บันทึกแบบ FEFO, ผูกผู้ป่วย, พรีวิว, ยกเลิก/แก้หัวใบ, list/detail/options และสิทธิ์ราย action — เรียก service ตรง
//! แบบ tests/stock_receipts.rs (fixture ร่วมอยู่ที่ tests/common/stock.rs) ส่วนรูปแบบ HTTP ของ 409 ยิงผ่าน router

mod common;

use axum::http::{Method, StatusCode};
use chrono::{Days, NaiveDate};
use common::stock::*;
use common::*;
use my_his_backend::audit::service as audit_service;
use my_his_backend::auth::CurrentUser;
use my_his_backend::domain::Resource;
use my_his_backend::item::service as item_service;
use my_his_backend::stock::service::issues::{
    self as issues, IssueHeaderInput, IssueInput, IssueLineInput, LotTaken, PreviewInput,
    PreviewLine, PreviewLineInput,
};
use my_his_backend::stock::StockError;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

/// บรรทัดใบเบิกที่ไม่ผูกผู้ป่วย
fn issue_line(item_id: Uuid, unit_id: Uuid, quantity: i32) -> IssueLineInput {
    IssueLineInput {
        item_id,
        unit_id,
        quantity,
        patient_id: None,
    }
}

/// บรรทัดใบเบิกที่ผูกผู้ป่วย (uuid ของผู้ป่วย)
fn patient_line(item_id: Uuid, unit_id: Uuid, quantity: i32, patient: Uuid) -> IssueLineInput {
    IssueLineInput {
        patient_id: Some(patient),
        ..issue_line(item_id, unit_id, quantity)
    }
}

/// ใบเบิกวันนี้ในปีงบ 2570 ปลายทาง "หอผู้ป่วยใน" ไม่มีเลขอ้างอิง/หมายเหตุ
fn issue(f: &Fixture, lines: Vec<IssueLineInput>) -> IssueInput<'static> {
    IssueInput {
        budget_year_id: f.year,
        issued_on: f.today,
        destination: "หอผู้ป่วยใน",
        ref_no: None,
        note: None,
        lines,
    }
}

/// บันทึกใบเบิกแล้วคืน (uuid, เลขที่ใบ)
async fn issue_ok(pool: &PgPool, f: &Fixture, input: IssueInput<'_>) -> (Uuid, String) {
    let created = issues::create(pool, &f.actor, input).await.unwrap();
    (created.public_id, created.doc_no)
}

fn insufficient_of<T: std::fmt::Debug>(result: Result<T, StockError>) -> (Uuid, i32) {
    match result {
        Err(StockError::InsufficientStock { item_id, available }) => (item_id, available),
        other => panic!("expected insufficient stock, got {other:?}"),
    }
}

fn is_forbidden<T>(result: Result<T, StockError>) -> bool {
    matches!(result, Err(StockError::Forbidden))
}

/// ผู้ป่วยตัวอย่าง (ใช้งานอยู่) คืน (id ภายใน, uuid)
async fn patient(pool: &PgPool, f: &Fixture) -> (i32, Uuid) {
    let user_id = f.actor.user.id.0;
    let prename = insert_prename(pool, user_id, &format!("นาย-{}", Uuid::new_v4())).await;
    // แบบ common::insert_patient แต่ bytea ปลอมไม่ซ้ำกัน (hn_idx/nap_no_idx เป็น unique) ให้สร้างได้หลายคน
    let fake = Uuid::new_v4().as_bytes().to_vec();
    sqlx::query_as(
        "insert into patient (hn, hn_idx, nap_no, nap_no_idx, prename_id, first_name, last_name,
                              sex, is_thai, created_by, updated_by)
         values ($1, $1, $1, $1, $2, $1, $1, 1, true, $3, $3) returning id, uuid",
    )
    .bind(fake)
    .bind(prename)
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// ล็อตที่แต่ละ movement `issue` ตัดไป ตามลำดับที่ลง ledger: (เลขล็อต, จำนวนหน่วยฐานที่ตัด — บวก)
async fn issued_lots(pool: &PgPool) -> Vec<(Option<String>, i32)> {
    sqlx::query_as(
        "select l.lot_no, -m.qty_delta from stock_movement m
         join stock_lot l on l.id = m.lot_id
         where m.movement_type = 'issue'
         order by m.id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// รับพาราเซตามอลสองล็อตที่ยังไม่หมดอายุ: A1 1 กล่อง (100 เม็ด, หมด +30 วัน) และ A2 30 เม็ด (หมด +60 วัน) = 130 เม็ด
async fn receive_para_130(pool: &PgPool, f: &Fixture) {
    receive(
        pool,
        f,
        f.today,
        vec![
            lot_line(f.para, f.boxed, 1, "A1", Some(f.today + Days::new(30))),
            lot_line(f.para, f.tablet, 30, "A2", Some(f.today + Days::new(60))),
        ],
    )
    .await;
}

/// ตรวจว่า error ของ SQL ชน constraint ชื่อนี้ (ข้อความของ Postgres มีชื่อ constraint/index เสมอ)
fn assert_violates<T: std::fmt::Debug>(result: Result<T, sqlx::Error>, constraint: &str) {
    match result {
        Err(sqlx::Error::Database(error)) => assert_eq!(
            error.constraint(),
            Some(constraint),
            "expected {constraint}, got {}",
            error.message()
        ),
        other => panic!("expected violation of {constraint}, got {other:?}"),
    }
}

/// ใบเบิก + บรรทัดหนึ่งของถุงมือที่ใส่ตรงด้วย SQL (ไม่ผ่าน service) คืน (id บรรทัดใบเบิก, id ล็อต, id บรรทัดใบรับ)
/// สำหรับเทสกฎของ DB — ไม่แตะคงเหลือ
async fn raw_issue_line(pool: &PgPool, f: &Fixture) -> (i32, i32, i32) {
    receive(pool, f, f.today, vec![line(f.glove, f.piece, 10)]).await;
    let (lot_id, receipt_line_id): (i32, i32) =
        sqlx::query_as("select lot_id, id from stock_receipt_line")
            .fetch_one(pool)
            .await
            .unwrap();
    let user_id = f.actor.user.id.0;
    let issue_id: i32 = sqlx::query_scalar(
        "insert into stock_issue (doc_no, budget_year_id, issued_on, destination, created_by, updated_by)
         select 'WD-RAW', id, $1, 'ward', $2, $2 from budget_year where uuid = $3
         returning id",
    )
    .bind(f.today)
    .bind(user_id)
    .bind(f.year)
    .fetch_one(pool)
    .await
    .unwrap();
    let line_id: i32 = sqlx::query_scalar(
        "insert into stock_issue_line (issue_id, item_id, unit_id, unit_factor, quantity, created_by)
         select $1, i.id, i.base_unit_id, 1, 5, $2 from item i where i.uuid = $3
         returning id",
    )
    .bind(issue_id)
    .bind(user_id)
    .bind(f.glove)
    .fetch_one(pool)
    .await
    .unwrap();
    (line_id, lot_id, receipt_line_id)
}

async fn insert_movement(
    pool: &PgPool,
    user_id: i32,
    lot_id: i32,
    movement_type: &str,
    qty_delta: i32,
    receipt_line_id: Option<i32>,
    issue_line_id: Option<i32>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into stock_movement
           (lot_id, movement_type, qty_delta, receipt_line_id, issue_line_id, created_by)
         values ($1, $2, $3, $4, $5, $6)",
    )
    .bind(lot_id)
    .bind(movement_type)
    .bind(qty_delta)
    .bind(receipt_line_id)
    .bind(issue_line_id)
    .bind(user_id)
    .execute(pool)
    .await
    .map(|_| ())
}

#[sqlx::test]
async fn issue_movements_must_be_negative_and_match_their_source(pool: PgPool) {
    let f = fixture(&pool).await;
    let uid = f.actor.user.id.0;
    let (issue_line, lot, receipt_line) = raw_issue_line(&pool, &f).await;

    assert_violates(
        insert_movement(&pool, uid, lot, "issue", 5, None, Some(issue_line)).await,
        "stock_movement_outbound_negative",
    );
    assert_violates(
        insert_movement(&pool, uid, lot, "issue", -5, Some(receipt_line), None).await,
        "stock_movement_source_matches_type",
    );
    assert_violates(
        insert_movement(&pool, uid, lot, "receive", 5, None, Some(issue_line)).await,
        "stock_movement_source_matches_type",
    );
    assert_violates(
        insert_movement(
            &pool,
            uid,
            lot,
            "issue",
            -5,
            Some(receipt_line),
            Some(issue_line),
        )
        .await,
        "stock_movement_one_source",
    );
    assert_violates(
        insert_movement(&pool, uid, lot, "issue", -5, None, None).await,
        "stock_movement_one_source",
    );
    // แถวที่ถูกต้องลงได้
    insert_movement(&pool, uid, lot, "issue", -5, None, Some(issue_line))
        .await
        .unwrap();
}

#[sqlx::test]
async fn an_issue_line_takes_each_lot_once(pool: PgPool) {
    let f = fixture(&pool).await;
    let uid = f.actor.user.id.0;
    let (issue_line, lot, _) = raw_issue_line(&pool, &f).await;

    insert_movement(&pool, uid, lot, "issue", -2, None, Some(issue_line))
        .await
        .unwrap();
    assert_violates(
        insert_movement(&pool, uid, lot, "issue", -3, None, Some(issue_line)).await,
        "stock_movement_issue_line_lot_uq",
    );
}

#[sqlx::test]
async fn issues_page_is_seeded_next_to_receipts(pool: PgPool) {
    let (label, group, permission) = seeded_page(&pool, "/stock/issues").await;
    assert_eq!(label, "เบิกจ่าย");
    assert_eq!(group.as_deref(), Some("คลัง"));
    assert_eq!(permission, "stock_issue.view");

    let (icon, same_group, after_receipts): (Option<String>, bool, bool) = sqlx::query_as(
        "select i.icon, i.ref_id = r.ref_id, i.sort_order > r.sort_order
         from pages i, pages r
         where i.route = '/stock/issues' and r.route = '/stock/receipts'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(icon.as_deref(), Some("package-minus"));
    assert!(
        same_group,
        "issues page must sit in the receipts page's group"
    );
    assert!(after_receipts, "issues page must come after receipts");
}

// ---- Task 3: บันทึกใบเบิก --------------------------------------------------------------------

#[sqlx::test]
async fn issue_posts_negative_movements_and_reduces_balance_in_base_units(pool: PgPool) {
    let f = fixture(&pool).await;
    let expiry = f.today + Days::new(365);
    receive(
        &pool,
        &f,
        f.today,
        vec![lot_line(f.para, f.boxed, 2, "A1", Some(expiry))],
    )
    .await;

    // 1 กล่อง × 100 เม็ด/กล่อง = 100 เม็ด
    let (id, doc_no) = issue_ok(
        &pool,
        &f,
        IssueInput {
            ref_no: Some(" REQ-1 "),
            ..issue(&f, vec![issue_line(f.para, f.boxed, 1)])
        },
    )
    .await;
    assert_eq!(doc_no, "WD2570-0001");
    assert_eq!(on_hand(&pool, f.para).await, 100);
    assert_eq!(movement_types(&pool).await, ["receive", "issue"]);
    assert_eq!(issued_lots(&pool).await, [(Some("A1".to_string()), 100)]);
    assert_ledger_matches_balance(&pool).await;

    let view = issues::get(&pool, &f.actor, id).await.unwrap();
    assert_eq!(view.issue.doc_no, "WD2570-0001");
    assert_eq!(view.issue.destination, "หอผู้ป่วยใน");
    assert_eq!(view.issue.ref_no.as_deref(), Some("REQ-1"));
    assert_eq!(view.issue.line_count, 1);
    assert!(!view.issue.has_patient);
    assert!(view.issue.cancelled_at.is_none());
    let line = &view.lines[0];
    assert_eq!(
        (
            line.line.item_name.as_str(),
            line.line.unit_name.as_str(),
            line.line.quantity,
            line.line.unit_factor,
            line.line.base_quantity,
            line.line.base_unit_name.as_str(),
            line.line.patient_public_id,
        ),
        ("พาราเซตามอล", "กล่อง", 1, 100, 100, "เม็ด", None)
    );
    assert_eq!(
        line.lots,
        [LotTaken {
            lot_no: Some("A1".to_string()),
            expiry_date: Some(expiry),
            quantity: 100,
        }]
    );

    // เลขที่ใบรันต่อในปีงบ
    let (_, second) = issue_ok(&pool, &f, issue(&f, vec![issue_line(f.para, f.tablet, 5)])).await;
    assert_eq!(second, "WD2570-0002");
    assert_eq!(on_hand(&pool, f.para).await, 95);
    assert_ledger_matches_balance(&pool).await;

    let after: Value = sqlx::query_scalar(
        "select metadata -> 'after' from audit_log
         where action = 'stock_issue_created' and target_type = 'stock_issue'
         order by id limit 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(after["doc_no"], "WD2570-0001");
    assert_eq!(after["destination"], "หอผู้ป่วยใน");
    assert_eq!(after["lines"], json!(["พาราเซตามอล · 1 กล่อง (= 100 เม็ด)"]));
}

#[sqlx::test]
async fn fefo_takes_the_earliest_expiry_and_skips_expired_lots(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(
        &pool,
        &f,
        f.today - Days::new(10),
        vec![
            lot_line(f.para, f.tablet, 50, "OLD", Some(f.today - Days::new(1))),
            lot_line(f.para, f.tablet, 30, "SOON", Some(f.today + Days::new(10))),
            lot_line(f.para, f.tablet, 100, "LATE", Some(f.today + Days::new(90))),
        ],
    )
    .await;

    // วันนี้ OLD หมดอายุแล้ว — ตัด SOON จนหมดแล้วต่อด้วย LATE
    issue_ok(&pool, &f, issue(&f, vec![issue_line(f.para, f.tablet, 40)])).await;
    assert_eq!(lot_on_hand(&pool, f.para, "OLD").await, 50);
    assert_eq!(lot_on_hand(&pool, f.para, "SOON").await, 0);
    assert_eq!(lot_on_hand(&pool, f.para, "LATE").await, 90);

    // เบิกย้อนหลัง: ณ วันนั้น OLD ยังไม่หมดอายุและหมดก่อน จึงถูกตัดก่อน
    issue_ok(
        &pool,
        &f,
        IssueInput {
            issued_on: f.today - Days::new(5),
            ..issue(&f, vec![issue_line(f.para, f.tablet, 20)])
        },
    )
    .await;
    assert_eq!(lot_on_hand(&pool, f.para, "OLD").await, 30);
    assert_eq!(
        issued_lots(&pool).await,
        [
            (Some("SOON".to_string()), 30),
            (Some("LATE".to_string()), 10),
            (Some("OLD".to_string()), 20),
        ]
    );
    assert_ledger_matches_balance(&pool).await;
}

#[sqlx::test]
async fn issue_more_than_usable_stock_is_refused_without_touching_stock(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_130(&pool, &f).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;

    // บรรทัดแรกพอ บรรทัดที่สองไม่พอ → ไม่หักอะไรเลยทั้งใบ
    let refused = issues::create(
        &pool,
        &f.actor,
        issue(
            &f,
            vec![
                issue_line(f.glove, f.piece, 5),
                issue_line(f.para, f.boxed, 2),
            ],
        ),
    )
    .await;
    assert_eq!(insufficient_of(refused), (f.para, 130));
    assert_eq!(on_hand(&pool, f.para).await, 130);
    assert_eq!(on_hand(&pool, f.glove).await, 10);
    assert_eq!(
        movement_types(&pool).await,
        ["receive", "receive", "receive"]
    );

    // เลขที่ใบไม่โดด
    let (_, doc_no) = issue_ok(
        &pool,
        &f,
        issue(&f, vec![issue_line(f.para, f.tablet, 130)]),
    )
    .await;
    assert_eq!(doc_no, "WD2570-0001");
    assert_eq!(on_hand(&pool, f.para).await, 0);
    assert_ledger_matches_balance(&pool).await;
}

#[sqlx::test]
async fn expired_only_stock_is_refused_with_zero_available(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(
        &pool,
        &f,
        f.today - Days::new(10),
        vec![lot_line(
            f.para,
            f.tablet,
            50,
            "OLD",
            Some(f.today - Days::new(1)),
        )],
    )
    .await;
    let refused = issues::create(
        &pool,
        &f.actor,
        issue(&f, vec![issue_line(f.para, f.tablet, 1)]),
    )
    .await;
    assert_eq!(insufficient_of(refused), (f.para, 0));
    assert_eq!(on_hand(&pool, f.para).await, 50);
}

async fn spawn_issue(
    pool: PgPool,
    actor: CurrentUser,
    input: IssueInput<'static>,
) -> tokio::task::JoinHandle<Result<issues::CreatedIssue, StockError>> {
    tokio::spawn(async move { issues::create(&pool, &actor, input).await })
}

#[sqlx::test]
async fn concurrent_issues_for_the_last_units_succeed_once(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 100)]).await;

    let first = spawn_issue(
        pool.clone(),
        f.actor.clone(),
        issue(&f, vec![issue_line(f.glove, f.piece, 100)]),
    )
    .await;
    let second = spawn_issue(
        pool.clone(),
        f.actor.clone(),
        issue(&f, vec![issue_line(f.glove, f.piece, 100)]),
    )
    .await;
    let (first, second) = (first.await.unwrap(), second.await.unwrap());
    assert_eq!(
        [first.is_ok(), second.is_ok()]
            .iter()
            .filter(|ok| **ok)
            .count(),
        1,
        "exactly one issue must succeed: {first:?} / {second:?}"
    );
    let refused = if first.is_ok() { second } else { first };
    assert_eq!(insufficient_of(refused), (f.glove, 0));
    assert_eq!(on_hand(&pool, f.glove).await, 0);
    assert_ledger_matches_balance(&pool).await;
}

#[sqlx::test]
async fn issue_date_must_be_in_an_active_budget_year_and_not_in_the_future(pool: PgPool) {
    let f = fixture(&pool).await;
    let uid = f.actor.user.id.0;
    receive(
        &pool,
        &f,
        f.today - Days::new(20),
        vec![line(f.glove, f.piece, 10)],
    )
    .await;
    let on = |issued_on: NaiveDate| IssueInput {
        issued_on,
        ..issue(&f, vec![issue_line(f.glove, f.piece, 1)])
    };

    assert_eq!(
        validation_of(issues::create(&pool, &f.actor, on(f.today + Days::new(1))).await),
        "issued date must not be in the future"
    );
    assert_eq!(
        validation_of(issues::create(&pool, &f.actor, on(f.today - Days::new(31))).await),
        "issued date is outside the budget year"
    );
    let inactive = insert_budget_year(&pool, uid, "2569", f.today, f.today, false).await;
    assert_eq!(
        validation_of(
            issues::create(
                &pool,
                &f.actor,
                IssueInput {
                    budget_year_id: inactive,
                    ..on(f.today)
                }
            )
            .await
        ),
        "budget year is inactive"
    );
    assert_eq!(
        validation_of(
            issues::create(
                &pool,
                &f.actor,
                IssueInput {
                    budget_year_id: Uuid::new_v4(),
                    ..on(f.today)
                }
            )
            .await
        ),
        "unknown budget year"
    );

    // ลงย้อนหลังในปีงบได้
    issue_ok(&pool, &f, on(f.today - Days::new(15))).await;
    assert_eq!(on_hand(&pool, f.glove).await, 9);
}

#[sqlx::test]
async fn lines_are_validated_against_units_limits_and_deleted_items(pool: PgPool) {
    let f = fixture(&pool).await;
    let uid = f.actor.user.id.0;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;
    let refused = |lines: Vec<IssueLineInput>| issues::create(&pool, &f.actor, issue(&f, lines));

    assert_eq!(
        validation_of(refused(Vec::new()).await),
        "at least one line is required"
    );
    assert_eq!(
        validation_of(refused((0..101).map(|_| issue_line(f.glove, f.piece, 1)).collect()).await),
        "too many lines"
    );
    assert_eq!(
        validation_of(
            issues::create(
                &pool,
                &f.actor,
                IssueInput {
                    destination: "  ",
                    ..issue(&f, vec![issue_line(f.glove, f.piece, 1)])
                }
            )
            .await
        ),
        "destination is required"
    );
    assert_eq!(
        validation_of(refused(vec![issue_line(f.glove, f.tablet, 1)]).await),
        "unit is not a unit of this item"
    );
    assert_eq!(
        validation_of(refused(vec![issue_line(f.glove, f.piece, 0)]).await),
        "quantity must be greater than 0"
    );
    // 200,001 กล่อง × 50 = 10,000,050 ชิ้น เกินเพดาน 10,000,000 หน่วยฐาน
    assert_eq!(
        validation_of(refused(vec![issue_line(f.glove, f.boxed, 200_001)]).await),
        "quantity is too large"
    );

    // รายการที่ปิดใช้งานแล้วแต่ยังมีของ เบิกได้
    sqlx::query("update item set is_active = false where uuid = $1")
        .bind(f.glove)
        .execute(&pool)
        .await
        .unwrap();
    issue_ok(&pool, &f, issue(&f, vec![issue_line(f.glove, f.piece, 2)])).await;
    assert_eq!(on_hand(&pool, f.glove).await, 8);
    // 1 กล่อง = 50 ชิ้น แต่เหลือ 8 — ยอดที่บอกกลับเป็นหน่วยฐาน
    assert_eq!(
        insufficient_of(refused(vec![issue_line(f.glove, f.boxed, 1)]).await),
        (f.glove, 8)
    );
    // รายการที่ถูกลบ = ไม่รู้จัก
    sqlx::query("update item set deleted_at = now(), deleted_by = $2 where uuid = $1")
        .bind(f.tube)
        .bind(uid)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        validation_of(refused(vec![issue_line(f.tube, f.piece, 1)]).await),
        "unknown item"
    );
}

// ---- Task 4: ผูกผู้ป่วยต่อบรรทัด -----------------------------------------------------------------

#[sqlx::test]
async fn patient_lines_need_a_linkable_item_and_an_active_patient(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_130(&pool, &f).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;
    let (patient_id, patient_uuid) = patient(&pool, &f).await;
    let refused = |lines: Vec<IssueLineInput>| issues::create(&pool, &f.actor, issue(&f, lines));

    assert_eq!(
        validation_of(refused(vec![patient_line(f.glove, f.piece, 1, patient_uuid)]).await),
        "item cannot be linked to a patient"
    );
    assert_eq!(
        validation_of(refused(vec![patient_line(f.para, f.tablet, 1, Uuid::new_v4())]).await),
        "unknown patient"
    );
    sqlx::query("update patient set is_active = false where id = $1")
        .bind(patient_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        validation_of(refused(vec![patient_line(f.para, f.tablet, 1, patient_uuid)]).await),
        "patient is inactive"
    );
    assert_eq!(
        movement_types(&pool).await,
        ["receive", "receive", "receive"]
    );
}

#[sqlx::test]
async fn patient_lines_need_patient_view_before_patient_checks(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_130(&pool, &f).await;
    let clerk = actor_with(&pool, all_of(Resource::StockIssue)).await;

    // ไม่มี patient.view → 403 ก่อนรู้ว่าผู้ป่วยมีอยู่จริงไหม
    assert!(is_forbidden(
        issues::create(
            &pool,
            &clerk,
            issue(&f, vec![patient_line(f.para, f.tablet, 1, Uuid::new_v4())])
        )
        .await
    ));
    // ใบที่ไม่ผูกผู้ป่วยเบิกได้ตามปกติ
    issues::create(
        &pool,
        &clerk,
        issue(&f, vec![issue_line(f.para, f.tablet, 1)]),
    )
    .await
    .unwrap();
}

/// พาราเซตามอลสองล็อต: X 30 เม็ด (หมด +10 วัน) และ Y 100 เม็ด (หมด +20 วัน) — คืนวันหมดอายุ (X, Y)
async fn receive_para_x30_y100(pool: &PgPool, f: &Fixture) -> (NaiveDate, NaiveDate) {
    let (x, y) = (f.today + Days::new(10), f.today + Days::new(20));
    receive(
        pool,
        f,
        f.today,
        vec![
            lot_line(f.para, f.tablet, 30, "X", Some(x)),
            lot_line(f.para, f.tablet, 100, "Y", Some(y)),
        ],
    )
    .await;
    (x, y)
}

#[sqlx::test]
async fn same_item_for_two_patients_takes_in_line_order(pool: PgPool) {
    let f = fixture(&pool).await;
    let (x, y) = receive_para_x30_y100(&pool, &f).await;
    let (_, first) = patient(&pool, &f).await;
    let (_, second) = patient(&pool, &f).await;

    let (id, _) = issue_ok(
        &pool,
        &f,
        issue(
            &f,
            vec![
                patient_line(f.para, f.tablet, 40, first),
                patient_line(f.para, f.tablet, 40, second),
            ],
        ),
    )
    .await;
    assert_eq!(
        issued_lots(&pool).await,
        [
            (Some("X".to_string()), 30),
            (Some("Y".to_string()), 10),
            (Some("Y".to_string()), 40),
        ]
    );
    let lot = |lot_no: &str, expiry: NaiveDate, quantity: i32| LotTaken {
        lot_no: Some(lot_no.to_string()),
        expiry_date: Some(expiry),
        quantity,
    };
    let view = issues::get(&pool, &f.actor, id).await.unwrap();
    assert!(view.issue.has_patient);
    let lines: Vec<_> = view
        .lines
        .iter()
        .map(|l| (l.line.patient_public_id, l.lots.clone()))
        .collect();
    assert_eq!(
        lines,
        [
            (Some(first), vec![lot("X", x, 30), lot("Y", y, 10)]),
            (Some(second), vec![lot("Y", y, 40)]),
        ]
    );
    assert_eq!(on_hand(&pool, f.para).await, 50);
    assert_ledger_matches_balance(&pool).await;
}

#[sqlx::test]
async fn second_line_of_the_same_item_reports_what_is_left_after_the_first(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(
        &pool,
        &f,
        f.today,
        vec![lot_line(
            f.para,
            f.tablet,
            100,
            "Z",
            Some(f.today + Days::new(30)),
        )],
    )
    .await;
    let (_, first) = patient(&pool, &f).await;
    let (_, second) = patient(&pool, &f).await;

    let refused = issues::create(
        &pool,
        &f.actor,
        issue(
            &f,
            vec![
                patient_line(f.para, f.tablet, 70, first),
                patient_line(f.para, f.tablet, 50, second),
            ],
        ),
    )
    .await;
    assert_eq!(insufficient_of(refused), (f.para, 30));
    assert_eq!(on_hand(&pool, f.para).await, 100);
}

#[sqlx::test]
async fn duplicate_item_for_the_same_patient_is_refused(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_130(&pool, &f).await;
    let (_, patient_uuid) = patient(&pool, &f).await;
    let refused = |lines: Vec<IssueLineInput>| issues::create(&pool, &f.actor, issue(&f, lines));

    assert_eq!(
        validation_of(
            refused(vec![
                patient_line(f.para, f.tablet, 1, patient_uuid),
                patient_line(f.para, f.boxed, 1, patient_uuid),
            ])
            .await
        ),
        "duplicate item for the same patient"
    );
    // ไม่ผูกผู้ป่วยทั้งสองบรรทัดก็นับเป็นคู่เดียวกัน (unique nulls not distinct)
    assert_eq!(
        validation_of(
            refused(vec![
                issue_line(f.para, f.tablet, 1),
                issue_line(f.para, f.tablet, 2),
            ])
            .await
        ),
        "duplicate item for the same patient"
    );
    // บรรทัดที่ผูกกับบรรทัดที่ไม่ผูกเป็นคนละคู่
    issue_ok(
        &pool,
        &f,
        issue(
            &f,
            vec![
                issue_line(f.para, f.tablet, 1),
                patient_line(f.para, f.tablet, 2, patient_uuid),
            ],
        ),
    )
    .await;
    assert_eq!(on_hand(&pool, f.para).await, 127);
}

#[sqlx::test]
async fn issue_audit_has_no_patient_identity(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_130(&pool, &f).await;
    let (_, patient_uuid) = patient(&pool, &f).await;

    let (id, doc_no) = issue_ok(
        &pool,
        &f,
        issue(&f, vec![patient_line(f.para, f.tablet, 5, patient_uuid)]),
    )
    .await;
    let metadata: String = sqlx::query_scalar(
        "select metadata::text from audit_log where action = 'stock_issue_created'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(metadata.contains("ผูกผู้ป่วย"), "{metadata}");
    assert!(!metadata.contains(&patient_uuid.to_string()), "{metadata}");
    let after: Value = sqlx::query_scalar(
        "select metadata -> 'after' -> 'lines' from audit_log where action = 'stock_issue_created'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(after, json!(["พาราเซตามอล · 5 เม็ด · ผูกผู้ป่วย"]));

    // API คืนแค่ uuid ของผู้ป่วย (ผ่าน router: ไม่มี id int ของผู้ป่วยใน body)
    let app = test_app(pool.clone()).await;
    insert_user_with_password(&pool, "store.keeper", "store-keeper-password-1", "admin").await;
    let (cookie, _) = login(&app, "store.keeper", "store-keeper-password-1").await;
    let response = send(
        &app,
        Method::GET,
        &format!("/api/stock/issues/{id}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body["docNo"], doc_no.as_str());
    let line = &response.body["lines"][0];
    assert_eq!(line["patientId"], patient_uuid.to_string());
    // ไม่มีช่องอื่นที่อ้างผู้ป่วย (เช่น id int ภายใน)
    let patient_keys: Vec<&String> = line
        .as_object()
        .unwrap()
        .keys()
        .filter(|key| key.to_lowercase().contains("patient"))
        .collect();
    assert_eq!(patient_keys, ["patientId"]);
}

// ---- Task 5: พรีวิว FEFO -----------------------------------------------------------------------

#[sqlx::test]
async fn preview_matches_the_saved_allocation_and_changes_nothing(pool: PgPool) {
    let f = fixture(&pool).await;
    let (x, y) = receive_para_x30_y100(&pool, &f).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;

    let preview = issues::preview(
        &pool,
        &f.actor,
        PreviewInput {
            issued_on: f.today,
            lines: vec![
                PreviewLineInput {
                    item_id: f.para,
                    unit_id: f.tablet,
                    quantity: 40,
                },
                PreviewLineInput {
                    item_id: f.glove,
                    unit_id: f.piece,
                    quantity: 4,
                },
            ],
        },
    )
    .await
    .unwrap();
    assert_eq!(
        preview,
        [
            PreviewLine::Taken(vec![
                LotTaken {
                    lot_no: Some("X".to_string()),
                    expiry_date: Some(x),
                    quantity: 30,
                },
                LotTaken {
                    lot_no: Some("Y".to_string()),
                    expiry_date: Some(y),
                    quantity: 10,
                },
            ]),
            // ถุงมือไม่ติดตามล็อต = ล็อตไม่ระบุ
            PreviewLine::Taken(vec![LotTaken {
                lot_no: None,
                expiry_date: None,
                quantity: 4,
            }]),
        ]
    );
    // พรีวิวไม่เปลี่ยนยอด
    assert_eq!(on_hand(&pool, f.para).await, 130);
    assert_eq!(on_hand(&pool, f.glove).await, 10);
    assert_eq!(
        movement_types(&pool).await,
        ["receive", "receive", "receive"]
    );

    // บันทึกจริงได้ล็อตเดียวกับพรีวิว
    let (id, _) = issue_ok(
        &pool,
        &f,
        issue(
            &f,
            vec![
                issue_line(f.para, f.tablet, 40),
                issue_line(f.glove, f.piece, 4),
            ],
        ),
    )
    .await;
    let saved: Vec<PreviewLine> = issues::get(&pool, &f.actor, id)
        .await
        .unwrap()
        .lines
        .into_iter()
        .map(|l| PreviewLine::Taken(l.lots))
        .collect();
    assert_eq!(saved, preview);
}

#[sqlx::test]
async fn preview_reports_short_lines_without_failing(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_130(&pool, &f).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;

    let preview = issues::preview(
        &pool,
        &f.actor,
        PreviewInput {
            issued_on: f.today,
            lines: vec![
                PreviewLineInput {
                    item_id: f.para,
                    unit_id: f.boxed,
                    quantity: 2,
                },
                PreviewLineInput {
                    item_id: f.glove,
                    unit_id: f.piece,
                    quantity: 5,
                },
            ],
        },
    )
    .await
    .unwrap();
    assert_eq!(
        preview,
        [
            PreviewLine::Short { available: 130 },
            PreviewLine::Taken(vec![LotTaken {
                lot_no: None,
                expiry_date: None,
                quantity: 5,
            }]),
        ]
    );
}

#[sqlx::test]
async fn preview_needs_create_permission(pool: PgPool) {
    let f = fixture(&pool).await;
    let viewer = actor_with(&pool, vec![perm("stock_issue.view")]).await;
    let input = PreviewInput {
        issued_on: f.today,
        lines: vec![PreviewLineInput {
            item_id: f.glove,
            unit_id: f.piece,
            quantity: 1,
        }],
    };
    assert!(is_forbidden(issues::preview(&pool, &viewer, input).await));
}

// ---- Task 6: ยกเลิกใบ + แก้หัวใบ ---------------------------------------------------------------

#[sqlx::test]
async fn cancel_returns_stock_to_the_same_lots_and_keeps_movements(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_x30_y100(&pool, &f).await;
    let (id, _) = issue_ok(&pool, &f, issue(&f, vec![issue_line(f.para, f.tablet, 40)])).await;
    assert_eq!(on_hand(&pool, f.para).await, 90);

    assert_eq!(
        validation_of(issues::cancel(&pool, &f.actor, id, "  ").await),
        "cancel reason is required"
    );
    issues::cancel(&pool, &f.actor, id, " ผิดหอ ").await.unwrap();

    assert_eq!(on_hand(&pool, f.para).await, 130);
    assert_eq!(lot_on_hand(&pool, f.para, "X").await, 30);
    assert_eq!(lot_on_hand(&pool, f.para, "Y").await, 100);
    let movements: Vec<(i32, String, i32, Option<i32>)> = sqlx::query_as(
        "select id, movement_type, qty_delta, reverses_id from stock_movement order by id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let (issue_x, issue_y) = (movements[2].0, movements[3].0);
    assert_eq!(
        movements
            .iter()
            .map(|(_, kind, qty, reverses)| (kind.as_str(), *qty, *reverses))
            .collect::<Vec<_>>(),
        [
            ("receive", 30, None),
            ("receive", 100, None),
            ("issue", -30, None),
            ("issue", -10, None),
            ("reversal", 30, Some(issue_x)),
            ("reversal", 10, Some(issue_y)),
        ]
    );
    // reversal อ้างบรรทัดใบเบิกเดียวกับแถวที่กลับ
    let mismatched: i64 = sqlx::query_scalar(
        "select count(*) from stock_movement r
         join stock_movement o on o.id = r.reverses_id
         where r.issue_line_id is distinct from o.issue_line_id or r.lot_id <> o.lot_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(mismatched, 0);
    assert_ledger_matches_balance(&pool).await;

    // ใบที่ยกเลิกยังอยู่ พร้อมบรรทัด/ล็อตเดิมและเหตุผล
    let view = issues::get(&pool, &f.actor, id).await.unwrap();
    assert_eq!(view.issue.cancel_reason.as_deref(), Some("ผิดหอ"));
    assert_eq!(view.issue.cancelled_by_name.as_deref(), Some("Tester"));
    assert!(view.issue.cancelled_at.is_some());
    assert_eq!(view.lines[0].lots.len(), 2);

    let details: Value =
        sqlx::query_scalar("select metadata from audit_log where action = 'stock_issue_cancelled'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        details,
        json!({ "before": { "cancel_reason": null }, "after": { "cancel_reason": "ผิดหอ" } })
    );
}

#[sqlx::test]
async fn cancel_twice_is_refused(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;
    let (id, _) = issue_ok(&pool, &f, issue(&f, vec![issue_line(f.glove, f.piece, 3)])).await;
    issues::cancel(&pool, &f.actor, id, "ซ้ำ").await.unwrap();
    assert_eq!(
        conflict_of(issues::cancel(&pool, &f.actor, id, "อีกครั้ง").await),
        "issue is already cancelled"
    );
    assert_eq!(on_hand(&pool, f.glove).await, 10);
    assert!(matches!(
        issues::cancel(&pool, &f.actor, Uuid::new_v4(), "ไม่มีใบนี้").await,
        Err(StockError::NotFound)
    ));
}

#[sqlx::test]
async fn cancel_is_refused_when_an_item_was_deleted(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;
    let (id, _) = issue_ok(&pool, &f, issue(&f, vec![issue_line(f.glove, f.piece, 10)])).await;
    // ของหมดแล้ว — ลบรายการได้
    item_service::delete(&pool, &f.actor, f.glove)
        .await
        .unwrap();

    assert_eq!(
        conflict_of(issues::cancel(&pool, &f.actor, id, "เบิกผิด").await),
        "an item on this issue has been deleted"
    );
    assert_eq!(on_hand(&pool, f.glove).await, 0);
    assert_eq!(movement_types(&pool).await, ["receive", "issue"]);
}

#[sqlx::test]
async fn cancel_returns_stock_into_an_expired_lot(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(
        &pool,
        &f,
        f.today - Days::new(10),
        vec![lot_line(
            f.para,
            f.tablet,
            50,
            "OLD",
            Some(f.today - Days::new(1)),
        )],
    )
    .await;
    let (id, _) = issue_ok(
        &pool,
        &f,
        IssueInput {
            issued_on: f.today - Days::new(5),
            ..issue(&f, vec![issue_line(f.para, f.tablet, 20)])
        },
    )
    .await;
    assert_eq!(lot_on_hand(&pool, f.para, "OLD").await, 30);

    // วันนี้ล็อตหมดอายุแล้ว แต่คืนของเข้าล็อตเดิมได้
    issues::cancel(&pool, &f.actor, id, "เบิกผิดคน")
        .await
        .unwrap();
    assert_eq!(lot_on_hand(&pool, f.para, "OLD").await, 50);
    assert_ledger_matches_balance(&pool).await;
}

#[sqlx::test]
async fn header_can_be_edited_and_is_audited_with_the_doc_no(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;
    let (id, doc_no) = issue_ok(&pool, &f, issue(&f, vec![issue_line(f.glove, f.piece, 1)])).await;
    let header = |destination: &'static str| IssueHeaderInput {
        destination,
        ref_no: Some(" R-9 "),
        note: Some("ด่วน"),
    };

    assert_eq!(
        validation_of(issues::update_header(&pool, &f.actor, id, header("  ")).await),
        "destination is required"
    );
    issues::update_header(&pool, &f.actor, id, header(" ER "))
        .await
        .unwrap();
    let view = issues::get(&pool, &f.actor, id).await.unwrap();
    assert_eq!(view.issue.destination, "ER");
    assert_eq!(view.issue.ref_no.as_deref(), Some("R-9"));
    assert_eq!(view.issue.note.as_deref(), Some("ด่วน"));
    // บรรทัดไม่เปลี่ยน
    assert_eq!(on_hand(&pool, f.glove).await, 9);

    let details: Value =
        sqlx::query_scalar("select metadata from audit_log where action = 'stock_issue_updated'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        details,
        json!({
            "before": { "destination": "หอผู้ป่วยใน", "ref_no": null, "note": null },
            "after": { "destination": "ER", "ref_no": "R-9", "note": "ด่วน" }
        })
    );
    // ชื่อรายการในหน้าประวัติ = เลขที่ใบ
    let activities = audit_service::list_activities(&pool, &f.actor, f.today, f.today)
        .await
        .unwrap();
    let mut rows: Vec<_> = activities
        .events
        .iter()
        .filter(|e| e.target_type.as_deref() == Some("stock_issue"))
        .map(|e| (e.action.clone(), e.target_label.clone()))
        .collect();
    rows.sort();
    assert_eq!(
        rows,
        [
            ("stock_issue_created".to_string(), Some(doc_no.clone())),
            ("stock_issue_updated".to_string(), Some(doc_no)),
        ]
    );
}

#[sqlx::test]
async fn cancelled_issue_header_cannot_be_edited(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;
    let (id, _) = issue_ok(&pool, &f, issue(&f, vec![issue_line(f.glove, f.piece, 1)])).await;
    issues::cancel(&pool, &f.actor, id, "ผิด").await.unwrap();
    assert_eq!(
        conflict_of(
            issues::update_header(
                &pool,
                &f.actor,
                id,
                IssueHeaderInput {
                    destination: "ER",
                    ref_no: None,
                    note: None,
                },
            )
            .await
        ),
        "issue is cancelled"
    );
}

// ---- Task 7: list / detail / options + สิทธิ์ราย action -----------------------------------------

#[sqlx::test]
async fn list_detail_and_options_show_what_the_form_needs(pool: PgPool) {
    let f = fixture(&pool).await;
    let a1_expiry = f.today + Days::new(30);
    receive(
        &pool,
        &f,
        f.today - Days::new(10),
        vec![
            lot_line(f.para, f.tablet, 50, "OLD", Some(f.today - Days::new(1))),
            line(f.glove, f.piece, 10),
        ],
    )
    .await;
    receive_para_130(&pool, &f).await;
    sqlx::query("update item set is_active = false where uuid = $1")
        .bind(f.glove)
        .execute(&pool)
        .await
        .unwrap();
    let (_, patient_uuid) = patient(&pool, &f).await;

    let (first, _) = issue_ok(
        &pool,
        &f,
        IssueInput {
            destination: "ER",
            ..issue(&f, vec![issue_line(f.glove, f.piece, 1)])
        },
    )
    .await;
    let (second, _) = issue_ok(
        &pool,
        &f,
        IssueInput {
            destination: "OPD",
            ..issue(&f, vec![patient_line(f.para, f.tablet, 5, patient_uuid)])
        },
    )
    .await;

    let options = issues::options(&pool, &f.actor).await.unwrap();
    // มีแต่รายการที่ยังมีของ (หลอดเก็บเลือดไม่มีของ) รวมที่ปิดใช้งาน — คงเหลือรวมล็อตหมดอายุ
    let items: Vec<_> = options
        .items
        .iter()
        .map(|v| {
            (
                v.item.name.as_str(),
                v.item.on_hand,
                v.item.is_active,
                v.item.patient_linkable,
                v.conversions
                    .iter()
                    .map(|c| (c.unit_name.as_str(), c.factor))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            ("พาราเซตามอล", 175, true, true, vec![("กล่อง", 100)]),
            ("ถุงมือ", 9, false, false, vec![("กล่อง", 50)]),
        ]
    );
    assert_eq!(options.destinations, ["OPD", "ER"]);
    assert!(options.budget_years.iter().any(|b| b.year == "2570"));

    let list = issues::list(&pool, &f.actor).await.unwrap();
    let rows: Vec<_> = list
        .iter()
        .map(|r| (r.public_id, r.doc_no.as_str(), r.has_patient, r.line_count))
        .collect();
    assert_eq!(
        rows,
        [
            (second, "WD2570-0002", true, 1),
            (first, "WD2570-0001", false, 1),
        ]
    );

    // ล็อต OLD หมดอายุแล้ว → ตัด A1 (หมดก่อน A2)
    let view = issues::get(&pool, &f.actor, second).await.unwrap();
    assert_eq!(
        view.lines[0].lots,
        [LotTaken {
            lot_no: Some("A1".to_string()),
            expiry_date: Some(a1_expiry),
            quantity: 5,
        }]
    );
    assert!(matches!(
        issues::get(&pool, &f.actor, Uuid::new_v4()).await,
        Err(StockError::NotFound)
    ));
}

#[sqlx::test]
async fn detail_keeps_the_patient_uuid_after_the_patient_is_deleted(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_130(&pool, &f).await;
    let (patient_id, patient_uuid) = patient(&pool, &f).await;
    let (id, _) = issue_ok(
        &pool,
        &f,
        issue(&f, vec![patient_line(f.para, f.tablet, 5, patient_uuid)]),
    )
    .await;
    soft_delete_row(&pool, "patient", patient_id, f.actor.user.id.0).await;

    let view = issues::get(&pool, &f.actor, id).await.unwrap();
    assert_eq!(view.lines[0].line.patient_public_id, Some(patient_uuid));
}

#[sqlx::test]
async fn each_issue_action_needs_its_own_permission(pool: PgPool) {
    let f = fixture(&pool).await;
    receive(&pool, &f, f.today, vec![line(f.glove, f.piece, 10)]).await;
    let (id, _) = issue_ok(&pool, &f, issue(&f, vec![issue_line(f.glove, f.piece, 1)])).await;
    let preview_input = || PreviewInput {
        issued_on: f.today,
        lines: vec![PreviewLineInput {
            item_id: f.glove,
            unit_id: f.piece,
            quantity: 1,
        }],
    };
    let header = || IssueHeaderInput {
        destination: "ER",
        ref_no: None,
        note: None,
    };
    let new_issue = || issue(&f, vec![issue_line(f.glove, f.piece, 1)]);

    // สิทธิ์ของเพจอื่นครบทุกตัวก็เข้าใบเบิกไม่ได้
    let outsider = actor_with(&pool, all_except(Resource::StockIssue)).await;
    assert!(is_forbidden(issues::list(&pool, &outsider).await));
    assert!(is_forbidden(issues::get(&pool, &outsider, id).await));
    assert!(is_forbidden(issues::options(&pool, &outsider).await));
    assert!(is_forbidden(
        issues::preview(&pool, &outsider, preview_input()).await
    ));
    assert!(is_forbidden(
        issues::create(&pool, &outsider, new_issue()).await
    ));
    assert!(is_forbidden(
        issues::update_header(&pool, &outsider, id, header()).await
    ));
    assert!(is_forbidden(
        issues::cancel(&pool, &outsider, id, "x").await
    ));

    let viewer = actor_with(&pool, vec![perm("stock_issue.view")]).await;
    issues::list(&pool, &viewer).await.unwrap();
    issues::get(&pool, &viewer, id).await.unwrap();
    issues::options(&pool, &viewer).await.unwrap();
    assert!(is_forbidden(
        issues::preview(&pool, &viewer, preview_input()).await
    ));
    assert!(is_forbidden(
        issues::create(&pool, &viewer, new_issue()).await
    ));
    assert!(is_forbidden(
        issues::update_header(&pool, &viewer, id, header()).await
    ));
    assert!(is_forbidden(issues::cancel(&pool, &viewer, id, "x").await));

    let creator = actor_with(&pool, vec![perm("stock_issue.create")]).await;
    issues::preview(&pool, &creator, preview_input())
        .await
        .unwrap();
    issues::create(&pool, &creator, new_issue()).await.unwrap();
    assert!(is_forbidden(issues::list(&pool, &creator).await));

    let editor = actor_with(&pool, vec![perm("stock_issue.update")]).await;
    issues::update_header(&pool, &editor, id, header())
        .await
        .unwrap();
    assert!(is_forbidden(issues::cancel(&pool, &editor, id, "x").await));

    let canceller = actor_with(&pool, vec![perm("stock_issue.delete")]).await;
    issues::cancel(&pool, &canceller, id, "x").await.unwrap();
    assert!(is_forbidden(
        issues::update_header(&pool, &canceller, id, header()).await
    ));
}

// ---- Task 8: HTTP ---------------------------------------------------------------------------

#[sqlx::test]
async fn insufficient_stock_409_carries_item_id_and_available(pool: PgPool) {
    let f = fixture(&pool).await;
    receive_para_130(&pool, &f).await;
    let app = test_app(pool.clone()).await;
    insert_user_with_password(&pool, "store.keeper", "store-keeper-password-1", "admin").await;
    let (cookie, _) = login(&app, "store.keeper", "store-keeper-password-1").await;
    let lines = json!([{ "itemId": f.para, "unitId": f.boxed, "quantity": 2 }]);

    let response = send(
        &app,
        Method::POST,
        "/api/stock/issues",
        Some(&cookie),
        Some(json!({
            "budgetYearId": f.year,
            "issuedOn": f.today,
            "destination": "ER",
            "lines": lines.clone(),
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.body);
    assert_eq!(response.body["error"], "insufficient stock");
    assert_eq!(response.body["itemId"], f.para.to_string());
    assert_eq!(response.body["available"], 130);

    // พรีวิวผ่าน router: บรรทัดที่ไม่พอเป็น status short ไม่ใช่ error
    let preview = send(
        &app,
        Method::POST,
        "/api/stock/issues/preview",
        Some(&cookie),
        Some(json!({ "issuedOn": f.today, "lines": lines.clone() })),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.body);
    assert_eq!(
        preview.body,
        json!([{ "status": "short", "available": 130 }])
    );

    // ฟิลด์ที่ไม่รู้จักถูกปฏิเสธ (deny_unknown_fields)
    let unknown = send(
        &app,
        Method::POST,
        "/api/stock/issues/preview",
        Some(&cookie),
        Some(json!({ "issuedOn": f.today, "lines": lines, "patientId": null })),
    )
    .await;
    assert!(unknown.status.is_client_error(), "{}", unknown.status);
}
