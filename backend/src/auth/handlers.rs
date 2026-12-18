//! ตรวจรูปแบบ input, แปลงผลลัพธ์และ error เป็น HTTP (ห้ามแตะ SQL — เรียก service เท่านั้น)

use std::net::IpAddr;

use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::{Extension, Json};
use axum_extra::extract::CookieJar;
use chrono::Utc;
use validator::Validate;

use crate::auth::dto::{ChangePasswordRequest, LoginConfigResponse, LoginRequest, UserResponse};
use crate::auth::{service, session, CurrentUser};
use crate::conn_guard::PeerAddr;
use crate::error::AppError;
use crate::state::AppState;
use crate::trusted_proxy::TrustedProxies;

#[tracing::instrument(skip(state, peer, jar, headers, payload))]
pub async fn login(
    State(state): State<AppState>,
    peer: Peer,
    jar: CookieJar,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<(CookieJar, Json<UserResponse>), AppError> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let result = service::login(
        &state.pool,
        &state.dummy_password_hash,
        &state.config,
        state.turnstile.as_deref(),
        service::LoginBudgets {
            unknown_name_audit: &state.unknown_login_audit,
            ip: &state.login_ip_budget,
            success: &state.login_success_budget,
        },
        service::LoginParams {
            username: &payload.username,
            password: &payload.password,
            turnstile_token: payload.turnstile_token.as_deref(),
            client: client_info(&headers, peer_ip(peer), &state.config.trusted_proxies),
            now: Utc::now(),
        },
    )
    .await?;

    let jar = jar.add(session::build_cookie(result.session_token));
    let response = UserResponse::from_domain(result.user, &result.permissions);

    Ok((jar, Json(response)))
}

/// หน้า login ถามก่อนแสดงฟอร์มว่าต้องแสดง widget Turnstile ไหม — site key อยู่ใน backend ที่เดียว (.env)
/// เปลี่ยน key ได้โดยไม่ต้อง build หน้าเว็บใหม่
#[tracing::instrument(skip(state))]
pub async fn login_config(State(state): State<AppState>) -> Json<LoginConfigResponse> {
    Json(LoginConfigResponse {
        turnstile_site_key: state
            .turnstile
            .as_ref()
            .map(|turnstile| turnstile.site_key().to_string()),
    })
}

// headers ต้องอยู่ใน skip เสมอ — มี Cookie (session token) ห้ามเข้า span/log
#[tracing::instrument(skip(state, peer, jar, headers))]
pub async fn logout(
    State(state): State<AppState>,
    peer: Peer,
    jar: CookieJar,
    headers: HeaderMap,
) -> Result<CookieJar, AppError> {
    if let Some(cookie) = jar.get(session::COOKIE_NAME) {
        let token_hash = session::hash_token(cookie.value());
        let client = client_info(&headers, peer_ip(peer), &state.config.trusted_proxies);
        service::logout(&state.pool, &token_hash, client).await?;
    }
    Ok(jar.remove(session::removal_marker()))
}

#[tracing::instrument(skip(state, peer, current_user, jar, headers))]
pub async fn logout_all(
    State(state): State<AppState>,
    peer: Peer,
    current_user: CurrentUser,
    jar: CookieJar,
    headers: HeaderMap,
) -> Result<CookieJar, AppError> {
    let client = client_info(&headers, peer_ip(peer), &state.config.trusted_proxies);
    service::logout_all(&state.pool, current_user.user.id, client).await?;
    Ok(jar.remove(session::removal_marker()))
}

/// ความยาว User-Agent สูงสุดที่เก็บ (header ยาวผิดปกติไม่ให้บวม audit_log)
const MAX_USER_AGENT_CHARS: usize = 512;

/// IP ต้นทางของ TCP connection (`app::make_service` ใส่ให้) — None เมื่อไม่ได้เสิร์ฟผ่าน make_service
type Peer = Option<Extension<ConnectInfo<PeerAddr>>>;

fn peer_ip(peer: Peer) -> Option<IpAddr> {
    peer.map(|Extension(ConnectInfo(PeerAddr(address)))| address.ip())
}

/// IP + User-Agent ของคำขอสำหรับประวัติการเข้าออก — อ่านแค่ X-Forwarded-For กับ User-Agent ไม่แตะ Cookie
fn client_info<'h>(
    headers: &'h HeaderMap,
    peer: Option<IpAddr>,
    trusted: &TrustedProxies,
) -> service::ClientInfo<'h> {
    service::ClientInfo {
        ip: client_ip(headers, peer, trusted),
        user_agent: headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .map(
                |value| match value.char_indices().nth(MAX_USER_AGENT_CHARS) {
                    Some((cut, _)) => &value[..cut],
                    None => value,
                },
            ),
    }
}

/// IP ของผู้ใช้ — ใช้ทั้งเป็น IP ใน audit และเป็นกุญแจของเพดาน login ต่อ IP (docs/infrastructure.md ข้อ 2)
///
/// - `peer` (ต้นทางของ TCP connection) อยู่ใน `TRUSTED_PROXY_CIDRS` (`frontend`): ใช้ค่าขวาสุดของ X-Forwarded-For ซึ่ง
///   Caddy ชั้นในเติมให้ (ชั้นนอกตั้ง `X-Real-IP` จากการเชื่อมต่อจริงทับค่าที่ผู้ใช้ส่งมา) ค่าทางซ้ายผู้ใช้ส่งมาเองได้จึงไม่เชื่อ
///   ไม่มี header/แปลงไม่ได้ = None
/// - `peer` อื่น (เช่น container อื่นยิง backend ตรง): header ถูกเมิน ใช้ที่อยู่ของ `peer` เอง จึงหนีเพดานไม่ได้
/// - ไม่รู้ `peer` (ไม่ได้เสิร์ฟผ่าน `app::make_service`): None
fn client_ip(
    headers: &HeaderMap,
    peer: Option<IpAddr>,
    trusted: &TrustedProxies,
) -> Option<IpAddr> {
    let peer = peer?.to_canonical();
    if !trusted.contains(peer) {
        return Some(peer);
    }
    headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .next_back()
        .and_then(|last| last.trim().parse().ok())
}

#[tracing::instrument(skip(current_user))]
pub async fn me(current_user: CurrentUser) -> Json<UserResponse> {
    Json(UserResponse::from_domain(
        current_user.user,
        &current_user.permissions,
    ))
}

#[tracing::instrument(skip(state, current_user, jar, payload))]
pub async fn change_password(
    State(state): State<AppState>,
    current_user: CurrentUser,
    jar: CookieJar,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<StatusCode, AppError> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let token_hash = jar
        .get(session::COOKIE_NAME)
        .map(|cookie| session::hash_token(cookie.value()))
        .ok_or(AppError::Unauthenticated)?;

    service::change_password(
        &state.pool,
        current_user.user.id,
        &payload.current_password,
        &payload.new_password,
        &token_hash,
    )
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(forwarded: &[&str]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for value in forwarded {
            map.append("x-forwarded-for", value.parse().unwrap());
        }
        map
    }

    const PROXY: &str = "10.231.1.10";

    fn proxies() -> TrustedProxies {
        "10.231.1.10/32".parse().unwrap()
    }

    fn ip(value: &str) -> Option<IpAddr> {
        Some(value.parse().unwrap())
    }

    #[test]
    fn client_ip_takes_the_rightmost_forwarded_address_from_a_trusted_peer() {
        let from_proxy = |forwarded: &[&str]| client_ip(&headers(forwarded), ip(PROXY), &proxies());
        assert_eq!(from_proxy(&[]), None);
        assert_eq!(from_proxy(&["203.0.113.7"]), ip("203.0.113.7"));
        // ค่าซ้ายสุดผู้ใช้ปลอมมาได้ — ใช้ค่าที่ proxy เติมท้าย
        assert_eq!(from_proxy(&["1.1.1.1, 203.0.113.7"]), ip("203.0.113.7"));
        assert_eq!(from_proxy(&["1.1.1.1", "203.0.113.8"]), ip("203.0.113.8"));
        assert_eq!(from_proxy(&["2001:db8::1"]), ip("2001:db8::1"));
        assert_eq!(from_proxy(&["not-an-ip"]), None);
        assert_eq!(from_proxy(&["203.0.113.7, unknown"]), None);
    }

    #[test]
    fn an_untrusted_peer_is_its_own_client_whatever_it_forwards() {
        let peer = ip("172.28.0.3");
        let seen = |forwarded: &[&str]| client_ip(&headers(forwarded), peer, &proxies());
        assert_eq!(seen(&["203.0.113.7"]), peer);
        assert_eq!(seen(&[]), peer);
        // ที่อยู่ IPv4-mapped ถูกแปลงกลับเป็น IPv4 ก่อนใช้นับ/บันทึก
        assert_eq!(
            client_ip(&headers(&[]), ip("::ffff:172.28.0.3"), &proxies()),
            peer
        );
    }

    #[test]
    fn without_a_peer_address_nothing_is_trusted() {
        assert_eq!(
            client_ip(&headers(&["203.0.113.7"]), None, &proxies()),
            None
        );
    }

    #[test]
    fn user_agent_is_capped() {
        let mut map = HeaderMap::new();
        map.insert(header::USER_AGENT, "a".repeat(2000).parse().unwrap());
        assert_eq!(
            client_info(&map, None, &proxies()).user_agent.map(str::len),
            Some(MAX_USER_AGENT_CHARS)
        );
    }
}
