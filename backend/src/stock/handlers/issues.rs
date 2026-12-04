//! HTTP ของใบเบิก — แปลงผลลัพธ์และ error เป็น HTTP เท่านั้น (ตรวจสิทธิ์/ค่าจริงอยู่ที่ `service::issues`)

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::error::AppError;
use crate::state::AppState;
use crate::stock::dto::issues::{
    CancelIssueRequest, CreateIssueRequest, CreatedIssueResponse, IssueDetailResponse,
    IssueItemOption, IssueLineResponse, IssueLotResponse, IssueOptionsResponse, IssueResponse,
    PreviewIssueRequest, PreviewLineResponse, UpdateIssueRequest,
};
use crate::stock::dto::{BudgetYearOption, UnitOption};
use crate::stock::repository::issues::IssueRow;
use crate::stock::service::issues::{
    self as service, IssueHeaderInput, IssueInput, IssueLineInput, LotTaken, PreviewInput,
    PreviewLine, PreviewLineInput,
};

fn to_response(row: IssueRow) -> IssueResponse {
    IssueResponse {
        id: row.public_id,
        doc_no: row.doc_no,
        budget_year_id: row.budget_year_public_id,
        budget_year: row.budget_year,
        issued_on: row.issued_on,
        destination: row.destination,
        ref_no: row.ref_no,
        note: row.note,
        line_count: row.line_count,
        has_patient: row.has_patient,
        created_by_name: row.created_by_name,
        created_at: row.created_at,
        cancelled_by_name: row.cancelled_by_name,
        cancelled_at: row.cancelled_at,
        cancel_reason: row.cancel_reason,
    }
}

fn to_lot_response(lot: LotTaken) -> IssueLotResponse {
    IssueLotResponse {
        lot_no: lot.lot_no,
        expiry_date: lot.expiry_date,
        quantity: lot.quantity,
    }
}

#[tracing::instrument(skip(state, current_user))]
pub async fn list(
    State(state): State<AppState>,
    current_user: CurrentUser,
) -> Result<Json<Vec<IssueResponse>>, AppError> {
    let rows = service::list(&state.pool, &current_user).await?;
    Ok(Json(rows.into_iter().map(to_response).collect()))
}

#[tracing::instrument(skip(state, current_user))]
pub async fn detail(
    State(state): State<AppState>,
    current_user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<IssueDetailResponse>, AppError> {
    let view = service::get(&state.pool, &current_user, id).await?;
    Ok(Json(IssueDetailResponse {
        issue: to_response(view.issue),
        lines: view
            .lines
            .into_iter()
            .map(|view| IssueLineResponse {
                id: view.line.public_id,
                item_id: view.line.item_public_id,
                item_name: view.line.item_name,
                unit_name: view.line.unit_name,
                unit_factor: view.line.unit_factor,
                quantity: view.line.quantity,
                base_quantity: view.line.base_quantity,
                base_unit_name: view.line.base_unit_name,
                patient_id: view.line.patient_public_id,
                lots: view.lots.into_iter().map(to_lot_response).collect(),
            })
            .collect(),
    }))
}

#[tracing::instrument(skip(state, current_user))]
pub async fn options(
    State(state): State<AppState>,
    current_user: CurrentUser,
) -> Result<Json<IssueOptionsResponse>, AppError> {
    let options = service::options(&state.pool, &current_user).await?;
    Ok(Json(IssueOptionsResponse {
        items: options
            .items
            .into_iter()
            .map(|view| IssueItemOption {
                id: view.item.public_id,
                name: view.item.name,
                category_name: view.item.category_name,
                base_unit_id: view.item.base_unit_public_id,
                base_unit_name: view.item.base_unit_name,
                track_lot: view.item.track_lot,
                track_expiry: view.item.track_expiry,
                patient_linkable: view.item.patient_linkable,
                is_active: view.item.is_active,
                on_hand: view.item.on_hand,
                conversions: view
                    .conversions
                    .into_iter()
                    .map(|c| UnitOption {
                        id: c.unit_public_id,
                        name: c.unit_name,
                        factor: c.factor,
                    })
                    .collect(),
            })
            .collect(),
        budget_years: options
            .budget_years
            .into_iter()
            .map(|b| BudgetYearOption {
                id: b.public_id,
                year: b.year,
                start_date: b.start_date,
                end_date: b.end_date,
            })
            .collect(),
        destinations: options.destinations,
    }))
}

#[tracing::instrument(skip(state, current_user, payload))]
pub async fn preview(
    State(state): State<AppState>,
    current_user: CurrentUser,
    Json(payload): Json<PreviewIssueRequest>,
) -> Result<Json<Vec<PreviewLineResponse>>, AppError> {
    let input = PreviewInput {
        issued_on: payload.issued_on,
        lines: payload
            .lines
            .iter()
            .map(|line| PreviewLineInput {
                item_id: line.item_id,
                unit_id: line.unit_id,
                quantity: line.quantity,
            })
            .collect(),
    };
    let lines = service::preview(&state.pool, &current_user, input).await?;
    Ok(Json(
        lines
            .into_iter()
            .map(|line| match line {
                PreviewLine::Taken(lots) => PreviewLineResponse::Ok {
                    lots: lots.into_iter().map(to_lot_response).collect(),
                },
                PreviewLine::Short { available } => PreviewLineResponse::Short { available },
            })
            .collect(),
    ))
}

#[tracing::instrument(skip(state, current_user, payload))]
pub async fn create(
    State(state): State<AppState>,
    current_user: CurrentUser,
    Json(payload): Json<CreateIssueRequest>,
) -> Result<(StatusCode, Json<CreatedIssueResponse>), AppError> {
    let input = IssueInput {
        budget_year_id: payload.budget_year_id,
        issued_on: payload.issued_on,
        destination: &payload.destination,
        ref_no: payload.ref_no.as_deref(),
        note: payload.note.as_deref(),
        lines: payload
            .lines
            .iter()
            .map(|line| IssueLineInput {
                item_id: line.item_id,
                unit_id: line.unit_id,
                quantity: line.quantity,
                patient_id: line.patient_id,
            })
            .collect(),
    };
    let created = service::create(&state.pool, &current_user, input).await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedIssueResponse {
            id: created.public_id,
            doc_no: created.doc_no,
        }),
    ))
}

#[tracing::instrument(skip(state, current_user, payload))]
pub async fn update(
    State(state): State<AppState>,
    current_user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateIssueRequest>,
) -> Result<StatusCode, AppError> {
    let input = IssueHeaderInput {
        destination: &payload.destination,
        ref_no: payload.ref_no.as_deref(),
        note: payload.note.as_deref(),
    };
    service::update_header(&state.pool, &current_user, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[tracing::instrument(skip(state, current_user, payload))]
pub async fn cancel(
    State(state): State<AppState>,
    current_user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<CancelIssueRequest>,
) -> Result<StatusCode, AppError> {
    service::cancel(&state.pool, &current_user, id, &payload.reason).await?;
    Ok(StatusCode::NO_CONTENT)
}
