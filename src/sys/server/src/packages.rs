use crate::builder::{resolve_flake_ref, validate_channel};
use crate::state::AppState;
use deskix_lib::PackageSearchItem;
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::process::Command;
use tracing::warn;

const DEFAULT_NIX_SEARCH_URL: &str = "https://search.nixos.org/backend";
// Public read-only credentials embedded by search.nixos.org frontend.
const NIX_SEARCH_USER: &str = "aWVSALXpZv";
const NIX_SEARCH_PASS: &str = "X8gPHnzL52wFEekuxsfQ9cSh";
const FLATHUB_SEARCH_URL: &str = "https://flathub.org/api/v2/search";
const FLATHUB_POPULAR_URL: &str = "https://flathub.org/api/v2/collection/popular?page=1&per_page=20";

#[derive(Deserialize)]
struct RawNixSearchEntry {
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct RawEsResponse {
    #[serde(default)]
    hits: RawEsHits,
}

#[derive(Deserialize, Default)]
struct RawEsHits {
    #[serde(default)]
    hits: Vec<RawEsHit>,
}

#[derive(Deserialize)]
struct RawEsHit {
    #[serde(rename = "_source", default)]
    source: RawEsPackage,
}

#[derive(Deserialize, Default)]
struct RawEsPackage {
    #[serde(default)]
    package_attr_name: String,
    #[serde(default)]
    package_pversion: String,
    #[serde(default)]
    package_description: Option<String>,
}

#[derive(Deserialize)]
struct RawFlathubResponse {
    #[serde(default)]
    hits: Vec<RawFlathubHit>,
}

#[derive(Deserialize)]
struct RawFlathubHit {
    #[serde(default)]
    app_id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    summary: String,
}

fn nix_search_base_url() -> String {
    std::env::var("DESKIX_NIX_SEARCH_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_NIX_SEARCH_URL.to_string())
}

pub fn pick_latest_aliases(bytes: &[u8]) -> HashMap<String, String> {
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return HashMap::new();
    };
    let Some(obj) = val.as_object() else {
        return HashMap::new();
    };

    let mut best: HashMap<String, (u64, String)> = HashMap::new();
    for entry in obj.values() {
        let Some(aliases) = entry.get("aliases").and_then(|a| a.as_object()) else {
            continue;
        };
        for alias in aliases.keys() {
            let Some(rest) = alias.strip_prefix("latest-") else {
                continue;
            };
            let Some((ver_str, channel)) = rest.split_once('-') else {
                continue;
            };
            let Ok(ver) = ver_str.parse::<u64>() else {
                continue;
            };
            if !channel.starts_with("nixos-") {
                continue;
            }
            match best.get(channel) {
                Some((cur_ver, _)) if *cur_ver >= ver => {}
                _ => {
                    best.insert(channel.to_string(), (ver, alias.clone()));
                }
            }
        }
    }

    best.into_iter().map(|(ch, (_, alias))| (ch, alias)).collect()
}

pub fn parse_nixos_es_response(bytes: &[u8]) -> Vec<PackageSearchItem> {
    let Ok(resp) = serde_json::from_slice::<RawEsResponse>(bytes) else {
        return Vec::new();
    };
    resp.hits
        .hits
        .into_iter()
        .filter(|h| !h.source.package_attr_name.is_empty())
        .map(|h| PackageSearchItem {
            name: h.source.package_attr_name,
            source: "nixpkgs".to_string(),
            version: h.source.package_pversion,
            description: h.source.package_description.unwrap_or_default(),
        })
        .collect()
}

pub fn parse_flathub_response(bytes: &[u8]) -> Vec<PackageSearchItem> {
    let Ok(resp) = serde_json::from_slice::<RawFlathubResponse>(bytes) else {
        return Vec::new();
    };
    resp.hits
        .into_iter()
        .filter(|h| !h.app_id.is_empty())
        .map(|h| {
            let name_trim = h.name.trim();
            let sum_trim = h.summary.trim();
            let description = if name_trim.is_empty() {
                sum_trim.to_string()
            } else if sum_trim.is_empty() {
                name_trim.to_string()
            } else if sum_trim
                .to_ascii_lowercase()
                .starts_with(&name_trim.to_ascii_lowercase())
            {
                sum_trim.to_string()
            } else {
                format!("{name_trim}: {sum_trim}")
            };
            PackageSearchItem {
                name: h.app_id,
                source: "flatpak".to_string(),
                version: String::new(),
                description,
            }
        })
        .collect()
}

pub fn escape_nix_regex(q: &str) -> String {
    let mut out = String::with_capacity(q.len());
    for ch in q.chars() {
        match ch {
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '^' | '$' | '|' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub fn parse_nix_search_json(bytes: &[u8]) -> Vec<PackageSearchItem> {
    let Ok(map) = serde_json::from_slice::<HashMap<String, RawNixSearchEntry>>(bytes) else {
        return Vec::new();
    };
    map.into_iter()
        .map(|(attr, entry)| {
            let name = strip_legacy_prefix(&attr);
            PackageSearchItem {
                name,
                source: "nixpkgs".to_string(),
                version: entry.version,
                description: entry.description,
            }
        })
        .collect()
}

fn strip_legacy_prefix(attr: &str) -> String {
    if let Some(rest) = attr.strip_prefix("legacyPackages.")
        && let Some((_arch, pkg)) = rest.split_once('.')
    {
        return pkg.to_string();
    }
    attr.to_string()
}

fn match_rank(name: &str, query_lower: &str) -> u8 {
    let name_lower = name.to_ascii_lowercase();
    if name_lower == query_lower {
        0
    } else if name_lower.starts_with(query_lower) {
        1
    } else if name_lower.contains(query_lower) {
        2
    } else {
        3
    }
}

async fn resolve_nixos_search_index(state: &AppState, channel: &str) -> Option<String> {
    {
        let cached = state.nix_search_aliases.read().await;
        if !cached.is_empty() {
            return cached
                .get(channel)
                .or_else(|| cached.get("nixos-unstable"))
                .cloned();
        }
    }

    let url = format!("{}/_aliases", nix_search_base_url());
    let resp = state
        .http_client
        .get(&url)
        .basic_auth(NIX_SEARCH_USER, Some(NIX_SEARCH_PASS))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    let discovered = pick_latest_aliases(&bytes);
    if discovered.is_empty() {
        return None;
    }

    let chosen = discovered
        .get(channel)
        .or_else(|| discovered.get("nixos-unstable"))
        .cloned();
    *state.nix_search_aliases.write().await = discovered;
    chosen
}

async fn resolve_nixpkgs_ref(state: &AppState) -> String {
    state
        .nixpkgs_ref
        .get_or_init(|| async {
            if let Ok(explicit) = std::env::var("DESKIX_NIXPKGS_REF") {
                let trimmed = explicit.trim();
                if !trimmed.is_empty() {
                    return trimmed.to_string();
                }
            }
            if let Ok(flake_ref) = resolve_flake_ref(&state.repo_dir) {
                let expr = format!("(builtins.getFlake \"{flake_ref}\").inputs.nixpkgs.outPath");
                let res = tokio::time::timeout(
                    Duration::from_secs(10),
                    Command::new("nix")
                        .args(["eval", "--impure", "--raw", "--expr", &expr])
                        .kill_on_drop(true)
                        .output(),
                )
                .await;
                if let Ok(Ok(out)) = res
                    && out.status.success()
                {
                    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !path.is_empty() {
                        return path;
                    }
                }
            }
            "nixpkgs".to_string()
        })
        .await
        .clone()
}

async fn search_nixpkgs(state: &AppState, query: &str, channel: &str) -> Vec<PackageSearchItem> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    if let Some(alias) = resolve_nixos_search_index(state, channel).await {
        let url = format!("{}/{alias}/_search", nix_search_base_url());
        let body = json!({
            "size": 40,
            "_source": ["package_attr_name", "package_pversion", "package_description"],
            "query": {
                "bool": {
                    "must": [{ "term": { "type": "package" } }],
                    "should": [
                        { "term": { "package_attr_name": { "value": trimmed, "boost": 20 } } },
                        { "prefix": { "package_attr_name": { "value": trimmed, "boost": 10 } } },
                        {
                            "multi_match": {
                                "query": trimmed,
                                "type": "bool_prefix",
                                "fields": [
                                    "package_attr_name^9",
                                    "package_pname^6",
                                    "package_programs^5",
                                    "package_description^1.3"
                                ]
                            }
                        }
                    ],
                    "minimum_should_match": 1
                }
            }
        });

        match state
            .http_client
            .post(&url)
            .basic_auth(NIX_SEARCH_USER, Some(NIX_SEARCH_PASS))
            .json(&body)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(bytes) = resp.bytes().await {
                    return parse_nixos_es_response(&bytes);
                }
            }
            Ok(resp) => {
                warn!(status = %resp.status(), %channel, "search.nixos.org returned error");
            }
            Err(e) => {
                warn!(?e, %channel, "search.nixos.org request failed; falling back to local nix search");
            }
        }
    }

    // Offline fallback using local pinned nixpkgs flake.
    if trimmed.len() < 2 {
        return Vec::new();
    }
    let nixpkgs_ref = resolve_nixpkgs_ref(state).await;
    let escaped = escape_nix_regex(trimmed);
    let res = tokio::time::timeout(
        Duration::from_secs(10),
        Command::new("nix")
            .args(["search", "--json", &nixpkgs_ref, &escaped])
            .kill_on_drop(true)
            .output(),
    )
    .await;

    match res {
        Ok(Ok(out)) if out.status.success() => parse_nix_search_json(&out.stdout),
        _ => Vec::new(),
    }
}

async fn search_flathub(state: &AppState, query: &str) -> Vec<PackageSearchItem> {
    let trimmed = query.trim();
    let res = if trimmed.is_empty() {
        state.http_client.get(FLATHUB_POPULAR_URL).send().await
    } else {
        state
            .http_client
            .post(FLATHUB_SEARCH_URL)
            .json(&json!({
                "query": trimmed,
                "hits_per_page": 25
            }))
            .send()
            .await
    };

    match res {
        Ok(resp) if resp.status().is_success() => resp
            .bytes()
            .await
            .ok()
            .map(|b| parse_flathub_response(&b))
            .unwrap_or_default(),
        Ok(resp) => {
            warn!(status = %resp.status(), "flathub search api returned error");
            Vec::new()
        }
        Err(e) => {
            warn!(?e, "flathub search api request failed");
            Vec::new()
        }
    }
}

pub async fn search_packages(
    state: &AppState,
    query: &str,
    kind: &str,
    channel: Option<&str>,
) -> Vec<PackageSearchItem> {
    let normalized_kind = match kind.trim().to_ascii_lowercase().as_str() {
        "nixpkgs" => "nixpkgs",
        "flatpak" => "flatpak",
        _ => "all",
    };
    let normalized_channel = channel
        .and_then(|c| validate_channel(c).ok())
        .unwrap_or_else(|| "nixos-26.05".to_string());
    let trimmed = query.trim();
    let query_lower = trimmed.to_ascii_lowercase();
    let cache_key = format!("{normalized_kind}:{normalized_channel}:{query_lower}");

    if let Some(cached) = state.pkg_search_cache.read().await.get(&cache_key).cloned() {
        return cached;
    }

    let (nix_items, flatpak_items) = match normalized_kind {
        "nixpkgs" => (
            search_nixpkgs(state, trimmed, &normalized_channel).await,
            Vec::new(),
        ),
        "flatpak" => (Vec::new(), search_flathub(state, trimmed).await),
        _ => tokio::join!(
            search_nixpkgs(state, trimmed, &normalized_channel),
            search_flathub(state, trimmed)
        ),
    };

    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut merged = Vec::new();
    for item in nix_items.into_iter().chain(flatpak_items) {
        if seen.insert((item.source.clone(), item.name.clone())) {
            merged.push(item);
        }
    }

    if !query_lower.is_empty() {
        merged.sort_by(|a, b| {
            match_rank(&a.name, &query_lower)
                .cmp(&match_rank(&b.name, &query_lower))
                .then_with(|| a.name.len().cmp(&b.name.len()))
        });
    }
    merged.truncate(50);

    if !merged.is_empty() {
        let mut cache = state.pkg_search_cache.write().await;
        if cache.len() >= 128 {
            cache.clear();
        }
        cache.insert(cache_key, merged.clone());
    }

    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_nix_regex_metacharacters() {
        assert_eq!(escape_nix_regex("c++.foo[1](bar)"), r"c\+\+\.foo\[1\]\(bar\)");
        assert_eq!(escape_nix_regex("ripgrep"), "ripgrep");
        assert_eq!(escape_nix_regex("a*b?c^d$e|f{g}\\h"), r"a\*b\?c\^d\$e\|f\{g\}\\h");
    }

    #[test]
    fn parses_nix_search_json_and_strips_legacy_prefix() {
        let raw = r#"{
            "legacyPackages.x86_64-linux.ripgrep": {
                "pname": "ripgrep",
                "version": "14.1.1",
                "description": "Fast regex search"
            },
            "legacyPackages.aarch64-linux.python3Packages.requests": {
                "pname": "requests",
                "version": "2.32.3",
                "description": "HTTP library"
            }
        }"#;
        let mut items = parse_nix_search_json(raw.as_bytes());
        items.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "python3Packages.requests");
        assert_eq!(items[0].source, "nixpkgs");
        assert_eq!(items[0].version, "2.32.3");
        assert_eq!(items[1].name, "ripgrep");
        assert_eq!(items[1].description, "Fast regex search");
    }

    #[test]
    fn picks_highest_nixos_search_alias_per_channel() {
        let raw = r#"{
            "idx-old": { "aliases": { "latest-50-nixos-26.05": {}, "latest-48-nixos-unstable": {} } },
            "idx-new": { "aliases": { "latest-53-nixos-26.05": {}, "latest-53-nixos-unstable": {}, "latest-53-images": {} } },
            "idx-mid": { "aliases": { "latest-51-nixos-26.05": {} } }
        }"#;
        let picked = pick_latest_aliases(raw.as_bytes());
        assert_eq!(picked.get("nixos-26.05").map(String::as_str), Some("latest-53-nixos-26.05"));
        assert_eq!(picked.get("nixos-unstable").map(String::as_str), Some("latest-53-nixos-unstable"));
        assert!(!picked.contains_key("images"));
    }

    #[test]
    fn parses_nixos_es_search_json() {
        let raw = r#"{
            "hits": {
                "hits": [
                    {
                        "_source": {
                            "package_attr_name": "neovim",
                            "package_pversion": "0.11.1",
                            "package_description": "Vim-fork focused on extensibility and usability"
                        }
                    },
                    {
                        "_source": {
                            "package_attr_name": "neovim-unwrapped",
                            "package_pversion": "0.11.1",
                            "package_description": null
                        }
                    }
                ]
            }
        }"#;
        let items = parse_nixos_es_response(raw.as_bytes());
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "neovim");
        assert_eq!(items[0].source, "nixpkgs");
        assert_eq!(items[0].version, "0.11.1");
        assert_eq!(items[1].name, "neovim-unwrapped");
        assert_eq!(items[1].description, "");
    }

    #[test]
    fn parses_flathub_v2_search_and_popular_json() {
        let raw = r#"{
            "hits": [
                {
                    "app_id": "com.spotify.Client",
                    "name": "Spotify",
                    "summary": "Online music streaming service"
                },
                {
                    "app_id": "org.mozilla.firefox",
                    "name": "Firefox",
                    "summary": "Firefox web browser"
                }
            ]
        }"#;
        let items = parse_flathub_response(raw.as_bytes());
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "com.spotify.Client");
        assert_eq!(items[0].source, "flatpak");
        assert_eq!(items[0].description, "Spotify: Online music streaming service");
        assert_eq!(items[1].name, "org.mozilla.firefox");
        assert_eq!(items[1].description, "Firefox web browser");
    }
}
