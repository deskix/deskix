use crate::builder::resolve_flake_ref;
use crate::state::AppState;
use deskix_lib::PackageSearchItem;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::process::Command;

const CURATED_NIXPKGS: &[(&str, &str)] = &[
    ("firefox", "Web browser"),
    ("chromium", "Open-source web browser"),
    ("brave", "Privacy-focused web browser"),
    ("vscode", "Visual Studio Code editor"),
    ("neovim", "Hyperextensible Vim-based text editor"),
    ("vim", "Modal text editor"),
    ("git", "Distributed version control system"),
    ("ripgrep", "Fast recursive regex search tool"),
    ("fd", "Simple and fast alternative to find"),
    ("jq", "Command-line JSON processor"),
    ("htop", "Interactive process viewer"),
    ("btop", "Resource monitor with CPU/RAM/disk/net"),
    ("tmux", "Terminal multiplexer"),
    ("zsh", "Z shell"),
    ("fish", "Friendly interactive shell"),
    ("alacritty", "GPU-accelerated terminal emulator"),
    ("foot", "Fast Wayland terminal emulator"),
    ("kitty", "GPU-based terminal emulator"),
    ("wezterm", "GPU-accelerated cross-platform terminal"),
    ("ghostty", "Fast native terminal emulator"),
    ("docker", "Container engine"),
    ("podman", "Daemonless container engine"),
    ("kubectl", "Kubernetes CLI"),
    ("k9s", "Kubernetes terminal UI"),
    ("terraform", "Infrastructure as code tool"),
    ("python3", "Python 3 interpreter"),
    ("nodejs", "Node.js JavaScript runtime"),
    ("rustc", "Rust compiler"),
    ("cargo", "Rust package manager"),
    ("go", "Go programming language"),
    ("gcc", "GNU Compiler Collection"),
    ("cmake", "Cross-platform build system generator"),
    ("curl", "Command-line HTTP transfer tool"),
    ("wget", "Non-interactive network downloader"),
    ("openssh", "OpenSSH client and server"),
    ("tailscale", "Mesh VPN built on WireGuard"),
    ("wireguard-tools", "WireGuard VPN userspace tools"),
    ("vlc", "Media player"),
    ("obs-studio", "Streaming and recording software"),
    ("blender", "3D creation suite"),
    ("gimp", "Raster graphics editor"),
    ("inkscape", "Vector graphics editor"),
    ("libreoffice", "Office productivity suite"),
    ("obsidian", "Markdown knowledge base"),
    ("slack", "Team messaging client"),
    ("discord", "Voice and text chat client"),
    ("signal-desktop", "Encrypted messaging client"),
    ("bitwarden-desktop", "Password manager client"),
    ("keepassxc", "Local password manager"),
    ("wireshark", "Network protocol analyzer"),
    ("nmap", "Network discovery and security scanner"),
    ("tree", "Directory tree listing utility"),
    ("unzip", "ZIP archive extraction utility"),
    ("bat", "Cat clone with syntax highlighting"),
    ("eza", "Modern replacement for ls"),
    ("fzf", "Command-line fuzzy finder"),
    ("starship", "Cross-shell prompt"),
    ("direnv", "Per-directory environment loader"),
    ("nixfmt", "Official Nix code formatter"),
    ("age", "Modern file encryption tool"),
    ("sops", "Encrypted secrets editor"),
];

const CURATED_FLATPAKS: &[(&str, &str)] = &[
    ("com.spotify.Client", "Spotify music streaming"),
    ("com.slack.Slack", "Slack team messaging"),
    ("us.zoom.Zoom", "Zoom video conferencing"),
    ("org.mozilla.firefox", "Firefox web browser"),
    ("com.discordapp.Discord", "Discord voice and text chat"),
    ("com.obsproject.Studio", "OBS Studio streaming/recording"),
    ("org.blender.Blender", "Blender 3D creation suite"),
    ("com.visualstudio.code", "Visual Studio Code"),
    ("md.obsidian.Obsidian", "Obsidian markdown notes"),
    ("org.gimp.GIMP", "GIMP image editor"),
    ("org.libreoffice.LibreOffice", "LibreOffice suite"),
    ("org.videolan.VLC", "VLC media player"),
    ("com.brave.Browser", "Brave web browser"),
    ("com.google.Chrome", "Google Chrome browser"),
    ("org.signal.Signal", "Signal encrypted messaging"),
    ("org.telegram.desktop", "Telegram desktop client"),
    ("org.inkscape.Inkscape", "Inkscape vector editor"),
    ("org.kde.kdenlive", "Kdenlive video editor"),
    ("com.bitwarden.desktop", "Bitwarden password manager"),
    ("org.keepassxc.KeePassXC", "KeePassXC password manager"),
    ("com.getpostman.Postman", "Postman API client"),
    ("io.dbeaver.DBeaverCommunity", "DBeaver database client"),
    ("com.valvesoftware.Steam", "Steam gaming platform"),
    ("org.freecad.FreeCAD", "FreeCAD parametric 3D CAD"),
    ("org.kicad.KiCad", "KiCad electronics design suite"),
    ("org.godotengine.Godot", "Godot game engine"),
    ("org.krita.Krita", "Krita digital painting"),
];

#[derive(Deserialize)]
struct RawNixSearchEntry {
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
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

fn filter_curated(query_lower: &str, kind: &str) -> Vec<PackageSearchItem> {
    let mut items = Vec::new();
    let include_nix = kind == "all" || kind == "nixpkgs";
    let include_flatpak = kind == "all" || kind == "flatpak";

    if include_nix {
        for &(name, desc) in CURATED_NIXPKGS {
            if query_lower.is_empty()
                || name.to_ascii_lowercase().contains(query_lower)
                || desc.to_ascii_lowercase().contains(query_lower)
            {
                items.push(PackageSearchItem {
                    name: name.to_string(),
                    source: "nixpkgs".to_string(),
                    version: String::new(),
                    description: desc.to_string(),
                });
            }
        }
    }

    if include_flatpak {
        for &(name, desc) in CURATED_FLATPAKS {
            if query_lower.is_empty()
                || name.to_ascii_lowercase().contains(query_lower)
                || desc.to_ascii_lowercase().contains(query_lower)
            {
                items.push(PackageSearchItem {
                    name: name.to_string(),
                    source: "flatpak".to_string(),
                    version: String::new(),
                    description: desc.to_string(),
                });
            }
        }
    }

    if !query_lower.is_empty() {
        items.sort_by(|a, b| {
            match_rank(&a.name, query_lower)
                .cmp(&match_rank(&b.name, query_lower))
                .then_with(|| a.name.cmp(&b.name))
        });
    }
    items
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

pub async fn search_packages(state: &AppState, query: &str, kind: &str) -> Vec<PackageSearchItem> {
    let normalized_kind = match kind.trim().to_ascii_lowercase().as_str() {
        "nixpkgs" => "nixpkgs",
        "flatpak" => "flatpak",
        _ => "all",
    };
    let trimmed = query.trim();
    let query_lower = trimmed.to_ascii_lowercase();

    let curated = filter_curated(&query_lower, normalized_kind);
    if trimmed.is_empty() {
        return curated.into_iter().take(40).collect();
    }

    let should_query_nix = (normalized_kind == "all" || normalized_kind == "nixpkgs")
        && trimmed.len() >= 2;

    if !should_query_nix {
        return curated;
    }

    let live_items = if let Some(cached) = state.pkg_search_cache.read().await.get(&query_lower).cloned() {
        cached
    } else {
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

        let parsed = match res {
            Ok(Ok(out)) if out.status.success() => {
                let mut items = parse_nix_search_json(&out.stdout);
                items.sort_by(|a, b| {
                    match_rank(&a.name, &query_lower)
                        .cmp(&match_rank(&b.name, &query_lower))
                        .then_with(|| a.name.cmp(&b.name))
                });
                items.truncate(50);
                items
            }
            _ => Vec::new(),
        };

        if !parsed.is_empty() {
            let mut cache = state.pkg_search_cache.write().await;
            if cache.len() >= 64 {
                cache.clear();
            }
            cache.insert(query_lower.clone(), parsed.clone());
        }
        parsed
    };

    if live_items.is_empty() {
        return curated;
    }

    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut merged = Vec::new();
    for item in curated.into_iter().chain(live_items) {
        if seen.insert((item.source.clone(), item.name.clone())) {
            merged.push(item);
        }
    }
    merged.sort_by(|a, b| {
        match_rank(&a.name, &query_lower)
            .cmp(&match_rank(&b.name, &query_lower))
            .then_with(|| a.name.cmp(&b.name))
    });
    merged.truncate(60);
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
    fn filters_curated_catalog_by_kind_and_query() {
        let nix_only = filter_curated("ripgrep", "nixpkgs");
        assert!(!nix_only.is_empty());
        assert!(nix_only.iter().all(|i| i.source == "nixpkgs"));
        assert_eq!(nix_only[0].name, "ripgrep");

        let fp_only = filter_curated("spotify", "flatpak");
        assert_eq!(fp_only.len(), 1);
        assert_eq!(fp_only[0].source, "flatpak");
        assert_eq!(fp_only[0].name, "com.spotify.Client");

        let all = filter_curated("firefox", "all");
        assert!(all.iter().any(|i| i.source == "nixpkgs"));
        assert!(all.iter().any(|i| i.source == "flatpak"));
    }
}
