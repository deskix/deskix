# Changelog

All notable changes to Deskix are documented in this file.

## [Unreleased]

### Added
- Automatic `hardware.nix` capture and placeholder deploy guardrail: SQLite migration `0003_binding_hardware_nix.sql`, `BindRequest::hardware_nix`, `NodeMessage::HardwareReport`, `dnode` capture order (`/etc/deskix/hardware.nix` → `/etc/nixos/hardware-configuration.nix` → QEMU `/nix/.ro-store` `9p` fallback), embedded `/etc/deskix/hardware.nix` + `boot.loader.grub.enable = false` in `src/nix/vm.nix`, server-side `validate_deploy_hardware` blocking deploys on missing/placeholder or heterogeneous group hardware (plus `EvalDiffView::warnings`), and `HardwareReport` backfill only when stored `hardware_nix` is empty/placeholder.
- Control-plane web configurator (`src/web`) and supporting APIs (Part 2D): persistent pure-`#000` top nav (`Fleet`, `Groups`, `Audit`, bind helper), `Cmd+K` `nixpkgs` + `flatpak` package search modal (`GET /api/packages/search`), group list & creation (`/groups`), group/node policy configurators (`/groups/[id]`, `/nodes/[id]`) with inherited vs. override visualization, raw `custom.nix` / `hardware.nix` editor, write-only RAM secrets vault, dry-run blast-radius diff drawer (`POST /api/eval` draft override support) with canary rollout targeting (`canary_node_ids` / `node_ids`), generations timeline with 1-click rollback & snapshot inspection, live `/ws/logs` build stream drawer, and filterable audit log + signing keys view (`/audit`).
- Node deployment, RAM secrets, and rollback engine (`5042003`): Ed25519 org closure signature verification prior to pulling, authenticated `nix copy --option require-sigs true` binary cache pulls, `tmpfs`-enforced `/run/deskix-secrets/` (`0700` dir, `0400` atomic files, stale pruning), sleep-inhibited 60s Dead-Man's-Switch probation (plus 120s boot-grace plumbing) with startup recovery, `dnode rollback`, WebSocket liveness & Pong-acked rollback alert delivery, TOFU key pinning, auto-starting `deskix-node.service` on bind, server reconnect desired-state reconciliation, and `POST /api/nodes/{id}/rollback`.
- Control-plane policy builder, binary cache, and signing (`069ed23`): SQLite migration `0002_control_plane.sql` (`generations`, `secrets`, `audit_logs`, group `channel`, node policy/hardware/cache token columns), typed `Policy` and deploy/secret protocol DTOs with redacted `SecretItem` debug output, pure-Rust Ed25519 org closure and Nix `.narinfo` signing, ChaCha20-Poly1305 encrypted secrets at rest with WebSocket `SecretEnvelope` push, isolated `git+file://` per-job eval/build workspaces with readable Nix error translation and `/ws/logs` streaming, authenticated HTTP Nix binary cache (`/cache/*`), `POST /api/groups`, `POST /api/generations/{id}/deploy`, and `/api/audit`.
- `README.md`, `LICENSE` (Apache-2.0), and `CHANGELOG.md`.
- `src/nix/module.nix` defining the `services.deskix` NixOS module with self-preserving `systemd.services.deskix-node`, `nix.gc` and `boot.loader.*.configurationLimit` defaults, and `deskix-policy.json` ingestion with readable errors for unknown `nixpkgs` attributes.
- `nixosModules.default` flake output pointing to `src/nix/module.nix`.
- Writable disk-backed `/nix/store` overlay (`diskSize = 8192`, `writableStore = true`, `writableStoreUseTmpfs = false`) in `src/nix/vm.nix`.
- Minimal pure-black fleet dashboard in `src/web/` and flake-packaged `dnode` + headless `nixvm` test VM (`09c1e48`).
- Ed25519 node binding flow, WebSocket challenge-response authentication, and 5-second telemetry heartbeats across `dserver` and `dnode` (`7edd4de`).
- `deskix-lib` Ed25519 crypto and protocol definitions plus initial SQLite migration `0001_init.sql` (`507e6d4`).
- Initial monorepo scaffold (`flake.nix`, Cargo workspace, SvelteKit 3 + `shadcn-svelte` SPA, `rust-embed` asset serving).

### Changed
- Replaced hardcoded package catalogs in `packages.rs` with live `search.nixos.org` (dynamic `_aliases` channel discovery + offline `nix search --json` fallback) and Flathub API v2 (`/api/v2/search` + `/api/v2/collection/popular`), forwarding the active Nix channel from group/node configurators.
- Removed `•`, `·`, `—`, and `–` separators across `src/web` and `src/sys` in favor of plain ASCII (`/`, `,`, `:`, `;`).
- Web UI polish: moved version text to muted bottom-right footer with no status dot, renamed `Blast Radius` → `Affected Nodes`, added `online`/`offline` text next to status dots, replaced `snake_case` UI labels (`ROLLED BACK`, formatted audit actions, snapshot/key labels), renamed `Policy` → `Settings` and `Raw .nix` → `Nix`, removed `⌘K` badge on `+ Add`, and replaced `Reset placeholder` with `Clear` in the hardware editor.
- Hardened `systemd.services.deskix-node` in `src/nix/module.nix` with `path` (`nix`, `systemd`, `coreutils`) and `KillMode = "process"`, and fixed `dnode`/`dserver` tracing `EnvFilter` binary targets (`5042003`).
- Added `deskix-data/` to `.gitignore` and marked interrupted `building` generations failed on `dserver` startup (`069ed23`).
- Migrated `src/nix/vm.nix` to import `./module.nix` instead of duplicating `systemd.services.deskix-node` inline.
- Consolidated repository layout under `src/{nix,sys/{lib,node,server},web}` with `dserver` and `dnode` binary names (`038668a`).

### Fixed
- Added server-side WebSocket idle liveness timeout (`12s`), `5s` send timeout, and reconnect-safe `WeakSender`/`same_channel` cleanup guard in `ws.rs` so blackholed or dropped nodes flip to `offline` cleanly without clobbering newer reconnected sessions.
- Persisted `dnode` activation and rollback `LogChunk` lines into `generations.build_log` (capped at 512 KiB) in `ws.rs`, with error line highlighting in `LogStreamDrawer.svelte` when reopening logs.
- Fixed live Generations status syncing across `building → ready → deployed / rolled_back` transitions in `LogStreamDrawer.svelte`, `nodes/[id]/+page.svelte`, and `groups/[id]/+page.svelte` (plus live `hardware_nix` sync without overwriting unsaved edits).
- Worked around upstream `dbus-broker-37` + `systemd-260` `Type=notify-reload` 90s reload hangs during `switch-to-configuration` in `src/nix/module.nix` using `Type = "notify"`, synchronous `busctl call ... ReloadConfig`, and `TimeoutStartSec = "15s"`.
