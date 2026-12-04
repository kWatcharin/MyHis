//! ผูก path กับ handler (ห้ามมีตรรกะธุรกิจ) — Router ตรวจแค่ว่า login แล้วหรือยัง (CurrentUser
//! extractor ทำให้อัตโนมัติ) ส่วนตรวจสิทธิ์ `stock_receipt.*` / `stock_issue.*` จริงอยู่ที่ service (docs/auth-design.md ข้อ 10)
//! ใบเบิกใช้รูปแบบเดียวกัน — `/stock/issues/options` และ `/stock/issues/preview` (POST อ่านอย่างเดียว ส่งทั้งใบเป็น body)
//! เป็น path คงที่ จึงไม่ชนกับ `/stock/issues/{id}`
//! `/stock/receipts/options` เป็น path คงที่ จึงมาก่อน `/stock/receipts/{id}` ได้ — แก้หัวใบเป็น PUT (ส่งครบสามช่อง)
//! ยกเลิกเป็น POST `…/cancel` เพราะไม่ใช่การลบแถว (ลง movement กลับรายการ + มีเหตุผล)

use axum::routing::{get, post};
use axum::Router;

use crate::state::AppState;
use crate::stock::handlers;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/stock/receipts",
            get(handlers::list).post(handlers::create),
        )
        .route("/stock/receipts/options", get(handlers::options))
        .route(
            "/stock/receipts/{id}",
            get(handlers::detail).put(handlers::update),
        )
        .route("/stock/receipts/{id}/cancel", post(handlers::cancel))
        .route("/stock/lots", get(handlers::lots))
        .route(
            "/stock/issues",
            get(handlers::issues::list).post(handlers::issues::create),
        )
        .route("/stock/issues/options", get(handlers::issues::options))
        .route("/stock/issues/preview", post(handlers::issues::preview))
        .route(
            "/stock/issues/{id}",
            get(handlers::issues::detail).put(handlers::issues::update),
        )
        .route("/stock/issues/{id}/cancel", post(handlers::issues::cancel))
}
