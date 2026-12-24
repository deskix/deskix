use crate::routes::ApiError;
use crate::state::{AppState, unix_now};
use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use axum::{
    Extension, Json,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use deskix_lib::{
    AuthCredentialsRequest, AuthStatusView, ChangePasswordRequest, crypto::generate_nonce_hex,
};
use ring::digest::{SHA256, digest};
use sqlx::{Row, SqlitePool};
use tracing::info;
use uuid::Uuid;

pub const SESSION_COOKIE_NAME: &str = "deskix_session";
pub const SESSION_TTL_SECS: i64 = 7 * 86400;
const MAX_LOGIN_FAILURES: usize = 10;
const LOGIN_WINDOW_SECS: i64 = 60;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
    pub username: String,
}

pub fn validate_username(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.len() < 3 || trimmed.len() > 64 {
        return Err("username must be 3 to 64 characters".into());
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    {
        return Err("username may only contain letters, digits, '.', '_', or '-'".into());
    }
    Ok(trimmed.to_string())
}

pub fn validate_password(raw: &str) -> Result<(), String> {
    if raw.len() < 8 {
        return Err("password must be at least 8 characters".into());
    }
    if raw.len() > 256 {
        return Err("password must be at most 256 characters".into());
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let mut salt_bytes = [0u8; 16];
    getrandom::fill(&mut salt_bytes).map_err(|e| format!("rng: {e}"))?;
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|e| format!("salt encode: {e}"))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("password hash: {e}"))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn hash_session_token(token: &str) -> String {
    hex::encode(digest(&SHA256, token.as_bytes()).as_ref())
}

pub fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        for part in raw.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix(&format!("{SESSION_COOKIE_NAME}="))
                && !val.is_empty()
            {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn should_set_secure_cookie(headers: &HeaderMap) -> bool {
    if let Ok(flag) = std::env::var("DESKIX_COOKIE_SECURE")
        && matches!(flag.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")
    {
        return true;
    }
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|p| p.eq_ignore_ascii_case("https"))
}

pub fn build_session_cookie(token: &str, max_age: i64, secure: bool) -> String {
    let base = format!(
        "{SESSION_COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}"
    );
    if secure {
        format!("{base}; Secure")
    } else {
        base
    }
}

pub async fn prune_expired_sessions(db: &SqlitePool) {
    let _ = sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
        .bind(unix_now())
        .execute(db)
        .await;
}

pub async fn create_session(db: &SqlitePool, user_id: &str) -> Result<String, ApiError> {
    let token = generate_nonce_hex()
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let token_hash = hash_session_token(&token);
    let now = unix_now();
    let expires_at = now + SESSION_TTL_SECS;

    prune_expired_sessions(db).await;

    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at, created_at)
         VALUES (?, ?, ?, ?)",
    )
    .bind(&token_hash)
    .bind(user_id)
    .bind(expires_at)
    .bind(now)
    .execute(db)
    .await?;

    Ok(token)
}

pub async fn resolve_session_user(
    db: &SqlitePool,
    headers: &HeaderMap,
) -> Option<(AuthUser, String)> {
    let token = extract_session_cookie(headers)?;
    let token_hash = hash_session_token(&token);
    let now = unix_now();
    let row = sqlx::query(
        "SELECT u.id, u.username
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ? AND s.expires_at > ?",
    )
    .bind(&token_hash)
    .bind(now)
    .fetch_optional(db)
    .await
    .ok()??;

    Some((
        AuthUser {
            id: row.get("id"),
            username: row.get("username"),
        },
        token_hash,
    ))
}

pub async fn seed_admin_from_env(db: &SqlitePool) {
    let (Ok(raw_user), Ok(raw_pass)) = (
        std::env::var("DESKIX_ADMIN_USER"),
        std::env::var("DESKIX_ADMIN_PASSWORD"),
    ) else {
        return;
    };

    let Ok(count_row) = sqlx::query("SELECT COUNT(*) AS cnt FROM users")
        .fetch_one(db)
        .await
    else {
        return;
    };
    let cnt: i64 = count_row.get("cnt");
    if cnt > 0 {
        return;
    }

    let Ok(username) = validate_username(&raw_user) else {
        tracing::warn!("ignoring invalid DESKIX_ADMIN_USER");
        return;
    };
    if validate_password(&raw_pass).is_err() {
        tracing::warn!("ignoring invalid DESKIX_ADMIN_PASSWORD (min 8 chars)");
        return;
    }
    let Ok(password_hash) = hash_password(&raw_pass) else {
        tracing::warn!("failed to hash DESKIX_ADMIN_PASSWORD");
        return;
    };

    let id = Uuid::new_v4().to_string();
    let res = sqlx::query(
        "INSERT INTO users (id, username, password_hash, role, created_at)
         VALUES (?, ?, ?, 'admin', ?)",
    )
    .bind(&id)
    .bind(&username)
    .bind(&password_hash)
    .bind(unix_now())
    .execute(db)
    .await;

    if res.is_ok() {
        info!(%username, "seeded initial admin user from environment");
    }
}

pub async fn require_admin(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    if let Some((user, _)) = resolve_session_user(&state.db, req.headers()).await {
        req.extensions_mut().insert(user);
        next.run(req).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "authentication required" })),
        )
            .into_response()
    }
}

async fn check_rate_limit(state: &AppState, username_lower: &str) -> Result<(), ApiError> {
    let now = unix_now();
    let mut map = state.login_failures.write().await;
    if let Some(entries) = map.get_mut(username_lower) {
        entries.retain(|ts| now - *ts < LOGIN_WINDOW_SECS);
        if entries.len() >= MAX_LOGIN_FAILURES {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "too many failed login attempts; try again later".into(),
            ));
        }
    }
    Ok(())
}

async fn record_login_failure(state: &AppState, username_lower: &str) {
    let now = unix_now();
    let mut map = state.login_failures.write().await;
    let entries = map.entry(username_lower.to_string()).or_default();
    entries.retain(|ts| now - *ts < LOGIN_WINDOW_SECS);
    entries.push(now);
}

async fn clear_login_failures(state: &AppState, username_lower: &str) {
    state.login_failures.write().await.remove(username_lower);
}

fn with_session_cookie(headers: &HeaderMap, token: &str, max_age: i64, mut resp: Response) -> Response {
    let cookie = build_session_cookie(token, max_age, should_set_secure_cookie(headers));
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    resp
}

pub async fn auth_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AuthStatusView>, ApiError> {
    let count_row = sqlx::query("SELECT COUNT(*) AS cnt FROM users")
        .fetch_one(&state.db)
        .await?;
    let cnt: i64 = count_row.get("cnt");
    if cnt == 0 {
        return Ok(Json(AuthStatusView {
            setup_required: true,
            authenticated: false,
            username: None,
        }));
    }

    if let Some((user, _)) = resolve_session_user(&state.db, &headers).await {
        Ok(Json(AuthStatusView {
            setup_required: false,
            authenticated: true,
            username: Some(user.username),
        }))
    } else {
        Ok(Json(AuthStatusView {
            setup_required: false,
            authenticated: false,
            username: None,
        }))
    }
}

pub async fn setup_admin(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AuthCredentialsRequest>,
) -> Result<Response, ApiError> {
    let username = validate_username(&req.username)
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    validate_password(&req.password)
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;

    let password_hash = hash_password(&req.password)
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let mut tx = state.db.begin().await?;
    let count_row = sqlx::query("SELECT COUNT(*) AS cnt FROM users")
        .fetch_one(&mut *tx)
        .await?;
    let cnt: i64 = count_row.get("cnt");
    if cnt > 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "admin account already configured".into(),
        ));
    }

    let user_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO users (id, username, password_hash, role, created_at)
         VALUES (?, ?, ?, 'admin', ?)",
    )
    .bind(&user_id)
    .bind(&username)
    .bind(&password_hash)
    .bind(unix_now())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let token = create_session(&state.db, &user_id).await?;
    state
        .record_audit(&username, "auth.setup", &user_id, "initial admin created")
        .await;

    let body = Json(AuthStatusView {
        setup_required: false,
        authenticated: true,
        username: Some(username),
    });
    let resp = (StatusCode::CREATED, body).into_response();
    Ok(with_session_cookie(&headers, &token, SESSION_TTL_SECS, resp))
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AuthCredentialsRequest>,
) -> Result<Response, ApiError> {
    let username = req.username.trim();
    let username_lower = username.to_ascii_lowercase();
    check_rate_limit(&state, &username_lower).await?;

    let row = sqlx::query(
        "SELECT id, username, password_hash FROM users WHERE LOWER(username) = ?",
    )
    .bind(&username_lower)
    .fetch_optional(&state.db)
    .await?;

    let Some(row) = row else {
        record_login_failure(&state, &username_lower).await;
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid username or password".into(),
        ));
    };

    let stored_hash: String = row.get("password_hash");
    if !verify_password(&req.password, &stored_hash) {
        record_login_failure(&state, &username_lower).await;
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid username or password".into(),
        ));
    }

    clear_login_failures(&state, &username_lower).await;
    let user_id: String = row.get("id");
    let canonical_username: String = row.get("username");
    let token = create_session(&state.db, &user_id).await?;
    state
        .record_audit(&canonical_username, "auth.login", &user_id, "")
        .await;

    let body = Json(AuthStatusView {
        setup_required: false,
        authenticated: true,
        username: Some(canonical_username),
    });
    let resp = (StatusCode::OK, body).into_response();
    Ok(with_session_cookie(&headers, &token, SESSION_TTL_SECS, resp))
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some((user, token_hash)) = resolve_session_user(&state.db, &headers).await {
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(&token_hash)
            .execute(&state.db)
            .await;
        state
            .record_audit(&user.username, "auth.logout", &user.id, "")
            .await;
    } else if let Some(token) = extract_session_cookie(&headers) {
        let token_hash = hash_session_token(&token);
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(&token_hash)
            .execute(&state.db)
            .await;
    }
    with_session_cookie(&headers, "", 0, StatusCode::NO_CONTENT.into_response())
}

pub async fn logout_all(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(&user.id)
        .execute(&state.db)
        .await?;
    state
        .record_audit(&user.username, "auth.logout_all", &user.id, "")
        .await;
    Ok(with_session_cookie(
        &headers,
        "",
        0,
        StatusCode::NO_CONTENT.into_response(),
    ))
}

pub async fn change_password(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Json(req): Json<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    validate_password(&req.new_password)
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;

    let row = sqlx::query("SELECT password_hash FROM users WHERE id = ?")
        .bind(&user.id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "user not found".into()))?;
    let current_hash: String = row.get("password_hash");
    if !verify_password(&req.current_password, &current_hash) {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "current password is incorrect".into(),
        ));
    }

    let new_hash = hash_password(&req.new_password)
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(&new_hash)
        .bind(&user.id)
        .execute(&state.db)
        .await?;

    // Keep only the current session active.
    if let Some((_, keep_hash)) = resolve_session_user(&state.db, &headers).await {
        sqlx::query("DELETE FROM sessions WHERE user_id = ? AND token_hash != ?")
            .bind(&user.id)
            .bind(&keep_hash)
            .execute(&state.db)
            .await?;
    }

    state
        .record_audit(&user.username, "auth.password_change", &user.id, "")
        .await;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        routing::{get, post},
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn argon2_hash_and_verify_roundtrip() {
        let hash = hash_password("correct-horse-battery").unwrap();
        assert!(hash.starts_with("$argon2"));
        assert!(verify_password("correct-horse-battery", &hash));
        assert!(!verify_password("wrong-password", &hash));
    }

    #[test]
    fn parses_session_cookie_header() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("foo=bar; deskix_session=abc123; theme=dark"),
        );
        assert_eq!(extract_session_cookie(&headers).as_deref(), Some("abc123"));
        assert_eq!(extract_session_cookie(&HeaderMap::new()), None);
    }

    async fn http_req(
        addr: std::net::SocketAddr,
        method: &str,
        path: &str,
        body: Option<&str>,
        cookie: Option<&str>,
    ) -> (u16, String, Option<String>) {
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let body_bytes = body.unwrap_or("").as_bytes();
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
        if body.is_some() {
            req.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body_bytes.len()
            ));
        }
        if let Some(c) = cookie {
            req.push_str(&format!("Cookie: {c}\r\n"));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).await.unwrap();
        if body.is_some() {
            stream.write_all(body_bytes).await.unwrap();
        }
        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).await.unwrap();
        let text = String::from_utf8_lossy(&resp).to_string();
        let (head, body_out) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let code: u16 = head
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let set_cookie = head
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("set-cookie:"))
            .and_then(|l| l.split_once(':'))
            .map(|(_, v)| v.trim().split(';').next().unwrap_or("").to_string());
        (code, body_out.to_string(), set_cookie)
    }

    #[tokio::test]
    async fn auth_flow_setup_login_guard_logout_and_rate_limit() {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let data_dir =
            std::env::temp_dir().join(format!("deskix-auth-test-{}", uuid::Uuid::new_v4()));
        let keys = crate::keys::ServerKeys::load_or_create(&data_dir).unwrap();
        let state = AppState::new(db, keys, data_dir.clone(), ".".into(), None);

        let protected = Router::new()
            .route("/api/nodes", get(crate::routes::list_nodes))
            .route("/api/auth/logout-all", post(logout_all))
            .route_layer(axum::middleware::from_fn_with_state(
                state.clone(),
                require_admin,
            ));
        let app = Router::new()
            .route("/api/health", get(crate::routes::health_handler))
            .route("/api/auth/status", get(auth_status))
            .route("/api/auth/setup", post(setup_admin))
            .route("/api/auth/login", post(login))
            .route("/api/auth/logout", post(logout))
            .merge(protected)
            .with_state(state);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        // Health is public; nodes requires auth.
        let (code, body, _) = http_req(addr, "GET", "/api/health", None, None).await;
        assert_eq!(code, 200);
        assert!(body.contains(env!("CARGO_PKG_VERSION")));
        let (code, _, _) = http_req(addr, "GET", "/api/nodes", None, None).await;
        assert_eq!(code, 401);

        // Setup creates admin and returns session cookie.
        let (code, body, _) = http_req(addr, "GET", "/api/auth/status", None, None).await;
        assert_eq!(code, 200);
        assert!(body.contains(r#""setup_required":true"#));

        let (code, _, cookie) = http_req(
            addr,
            "POST",
            "/api/auth/setup",
            Some(r#"{"username":"alice","password":"super-secret-password"}"#),
            None,
        )
        .await;
        assert_eq!(code, 201);
        let c1 = cookie.expect("expected Set-Cookie");

        // Second setup must be rejected.
        let (code, _, _) = http_req(
            addr,
            "POST",
            "/api/auth/setup",
            Some(r#"{"username":"mallory","password":"super-secret-password"}"#),
            None,
        )
        .await;
        assert_eq!(code, 409);

        // Protected route works with session cookie.
        let (code, _, _) = http_req(addr, "GET", "/api/nodes", None, Some(&c1)).await;
        assert_eq!(code, 200);

        // Logout invalidates the session.
        let (code, _, _) = http_req(addr, "POST", "/api/auth/logout", None, Some(&c1)).await;
        assert_eq!(code, 204);
        let (code, _, _) = http_req(addr, "GET", "/api/nodes", None, Some(&c1)).await;
        assert_eq!(code, 401);

        // Login restores access; logout-all revokes both sessions.
        let (code, _, c2) = http_req(
            addr,
            "POST",
            "/api/auth/login",
            Some(r#"{"username":"alice","password":"super-secret-password"}"#),
            None,
        )
        .await;
        assert_eq!(code, 200);
        let c2 = c2.unwrap();
        let (code, _, c3) = http_req(
            addr,
            "POST",
            "/api/auth/login",
            Some(r#"{"username":"alice","password":"super-secret-password"}"#),
            None,
        )
        .await;
        assert_eq!(code, 200);
        let c3 = c3.unwrap();
        let (code, _, _) = http_req(addr, "POST", "/api/auth/logout-all", None, Some(&c2)).await;
        assert_eq!(code, 204);
        assert_eq!(http_req(addr, "GET", "/api/nodes", None, Some(&c2)).await.0, 401);
        assert_eq!(http_req(addr, "GET", "/api/nodes", None, Some(&c3)).await.0, 401);

        // 10 bad logins trigger 429 rate limit.
        for _ in 0..MAX_LOGIN_FAILURES {
            let (code, _, _) = http_req(
                addr,
                "POST",
                "/api/auth/login",
                Some(r#"{"username":"alice","password":"wrong-password"}"#),
                None,
            )
            .await;
            assert_eq!(code, 401);
        }
        let (code, _, _) = http_req(
            addr,
            "POST",
            "/api/auth/login",
            Some(r#"{"username":"alice","password":"wrong-password"}"#),
            None,
        )
        .await;
        assert_eq!(code, 429);

        srv.abort();
        let _ = std::fs::remove_dir_all(&data_dir);
    }
}
