use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use futures_util::stream;
use serde::Deserialize;
use std::path::{Path as FsPath, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

const NIX_B32: &[u8; 32] = b"0123456789abcdfghijklmnpqrsvwxyz";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NixPathInfo {
    nar_hash: String,
    nar_size: u64,
    #[serde(default)]
    references: Vec<String>,
    deriver: Option<String>,
    #[serde(default)]
    signatures: Vec<String>,
}

pub fn is_valid_nix32_hash(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| NIX_B32.contains(&b))
}

pub fn store_hash(store_path: &str) -> Option<&str> {
    let base = FsPath::new(store_path).file_name()?.to_str()?;
    let hash = base.split('-').next()?;
    if is_valid_nix32_hash(hash) {
        Some(hash)
    } else {
        None
    }
}

pub fn to_nix_base32(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let len = (bytes.len() * 8 - 1) / 5 + 1;
    let mut out = String::with_capacity(len);
    for n in (0..len).rev() {
        let b = n * 5;
        let i = b / 8;
        let j = b % 8;
        let mut c = (bytes[i] as u32) >> j;
        if i + 1 < bytes.len() {
            c |= (bytes[i + 1] as u32) << (8 - j);
        }
        out.push(NIX_B32[(c & 0x1f) as usize] as char);
    }
    out
}

pub fn sri_to_nix32(sri: &str) -> Result<String, String> {
    let (algo, b64) = sri
        .split_once('-')
        .ok_or_else(|| format!("invalid SRI hash: {sri}"))?;
    let raw = B64
        .decode(b64)
        .map_err(|e| format!("invalid SRI base64: {e}"))?;
    Ok(format!("{algo}:{}", to_nix_base32(&raw)))
}

// Index a built closure's store paths so only Deskix-managed paths are served.
pub async fn index_closure(state: &AppState, store_path: &str) -> Result<usize, String> {
    let out = Command::new("nix")
        .args(["path-info", "-r", store_path])
        .output()
        .await
        .map_err(|e| format!("run nix path-info -r: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("nix path-info -r failed: {err}"));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut index = state.cache_index.write().await;
    let mut count = 0usize;
    for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(hash) = store_hash(line) {
            index.insert(hash.to_string(), PathBuf::from(line));
            count += 1;
        }
    }
    Ok(count)
}

async fn check_cache_auth(state: &AppState, headers: &HeaderMap) -> bool {
    let Some(raw) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };

    let token = if let Some(bearer) = raw.strip_prefix("Bearer ") {
        bearer.trim().to_string()
    } else if let Some(basic) = raw.strip_prefix("Basic ") {
        let Ok(decoded) = B64.decode(basic.trim()) else {
            return false;
        };
        let Ok(creds) = String::from_utf8(decoded) else {
            return false;
        };
        match creds.split_once(':') {
            Some((_, pass)) => pass.to_string(),
            None => return false,
        }
    } else {
        return false;
    };

    if token.is_empty() {
        return false;
    }

    if let Some(ref admin) = state.admin_cache_token
        && !admin.is_empty()
        && constant_time_eq(admin.as_bytes(), token.as_bytes())
    {
        return true;
    }

    sqlx::query("SELECT 1 FROM nodes WHERE cache_token = ? AND cache_token != ''")
        .bind(&token)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        .is_some()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(
            header::WWW_AUTHENTICATE,
            "Basic realm=\"deskix-cache\", Bearer realm=\"deskix-cache\"",
        )],
        "unauthorized",
    )
        .into_response()
}

async fn query_path_info(store_path: &FsPath) -> Result<NixPathInfo, String> {
    let out = Command::new("nix")
        .args([
            "path-info",
            "--json",
            "--json-format",
            "1",
            &store_path.to_string_lossy(),
        ])
        .output()
        .await
        .map_err(|e| format!("run nix path-info: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("nix path-info failed: {err}"));
    }

    let map: std::collections::HashMap<String, NixPathInfo> =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("parse path-info json: {e}"))?;
    map.into_values()
        .next()
        .ok_or_else(|| "empty path-info response".into())
}

pub async fn nix_cache_info(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !check_cache_auth(&state, &headers).await {
        return unauthorized();
    }
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/x-nix-cache-info")],
        "StoreDir: /nix/store\nWantMassQuery: 1\nPriority: 30\n",
    )
        .into_response()
}

pub async fn serve_narinfo(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(file): Path<String>,
) -> Response {
    if !check_cache_auth(&state, &headers).await {
        return unauthorized();
    }

    let Some(hash) = file.strip_suffix(".narinfo") else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if !is_valid_nix32_hash(hash) {
        return (StatusCode::BAD_REQUEST, "invalid store hash").into_response();
    }

    let store_path = {
        let index = state.cache_index.read().await;
        index.get(hash).cloned()
    };
    let Some(store_path) = store_path else {
        return (StatusCode::NOT_FOUND, "store path not cached").into_response();
    };

    let info = match query_path_info(&store_path).await {
        Ok(i) => i,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };
    let nar_hash = match sri_to_nix32(&info.nar_hash) {
        Ok(h) => h,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };

    let mut sorted_refs = info.references.clone();
    sorted_refs.sort();
    let refs = sorted_refs
        .iter()
        .filter_map(|r| FsPath::new(r).file_name().and_then(|s| s.to_str()))
        .collect::<Vec<_>>()
        .join(" ");

    let mut body = format!(
        "StorePath: {}\nURL: nar/{hash}.nar\nCompression: none\nFileHash: {nar_hash}\nFileSize: {}\nNarHash: {nar_hash}\nNarSize: {}\n",
        store_path.display(),
        info.nar_size,
        info.nar_size
    );
    if !refs.is_empty() {
        body.push_str(&format!("References: {refs}\n"));
    }
    if let Some(deriver) = info
        .deriver
        .as_deref()
        .and_then(|d| FsPath::new(d).file_name().and_then(|s| s.to_str()))
    {
        body.push_str(&format!("Deriver: {deriver}\n"));
    }
    let deskix_sig = state.keys.sign_narinfo(
        &store_path.to_string_lossy(),
        &nar_hash,
        info.nar_size,
        &sorted_refs,
    );
    for sig in &info.signatures {
        if sig != &deskix_sig {
            body.push_str(&format!("Sig: {sig}\n"));
        }
    }
    body.push_str(&format!("Sig: {deskix_sig}\n"));

    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/x-nix-narinfo")],
        body,
    )
        .into_response()
}

pub async fn serve_nar(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(file): Path<String>,
) -> Response {
    if !check_cache_auth(&state, &headers).await {
        return unauthorized();
    }

    let Some(hash) = file.strip_suffix(".nar") else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if !is_valid_nix32_hash(hash) {
        return (StatusCode::BAD_REQUEST, "invalid store hash").into_response();
    }

    let store_path = {
        let index = state.cache_index.read().await;
        index.get(hash).cloned()
    };
    let Some(store_path) = store_path else {
        return (StatusCode::NOT_FOUND, "store path not cached").into_response();
    };

    let info = match query_path_info(&store_path).await {
        Ok(i) => i,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };

    let mut child = match Command::new("nix")
        .args(["store", "dump-path", &store_path.to_string_lossy()])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("spawn nix store dump-path: {e}"),
            )
                .into_response();
        }
    };

    let Some(stdout) = child.stdout.take() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "missing dump-path stdout").into_response();
    };

    let byte_stream = stream::unfold((stdout, child), |(mut stdout, mut child)| async move {
        let mut buf = vec![0u8; 64 * 1024];
        match stdout.read(&mut buf).await {
            Ok(0) | Err(_) => {
                let _ = child.wait().await;
                None
            }
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(buf), (stdout, child)))
            }
        }
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/x-nix-nar")
        .header(header::CONTENT_LENGTH, info.nar_size.to_string())
        .body(Body::from_stream(byte_stream))
        .unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "stream error").into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_sri_to_nix32() {
        let out = sri_to_nix32("sha256-CkMIecJm+LV/QJKg+TXPP6zUi7zN5XYNR0jKQFFx6Wk=").unwrap();
        assert_eq!(out, "sha256:0sg9f58l1jj88w6pdrfdpj5x9b1zrwszk84j81zvby36q9whhhqa");
    }

    #[test]
    fn validates_store_hash() {
        assert_eq!(
            store_hash("/nix/store/z0aa2q4na37935vfym1glsijjd114gld-dx-p"),
            Some("z0aa2q4na37935vfym1glsijjd114gld")
        );
        assert_eq!(store_hash("/nix/store/bad"), None);
        assert!(!is_valid_nix32_hash("../etc/passwd"));
    }
}
