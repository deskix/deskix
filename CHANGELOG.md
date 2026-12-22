# Changelog

All notable changes to Deskix are documented in this file.

## [Unreleased]

### Added
- `README.md`, `LICENSE` (Apache-2.0), and `CHANGELOG.md`.
- `src/nix/module.nix` defining the `services.deskix` NixOS module with self-preserving `systemd.services.deskix-node`, `nix.gc` and `boot.loader.*.configurationLimit` defaults, and `deskix-policy.json` ingestion with readable errors for unknown `nixpkgs` attributes.
- `nixosModules.default` flake output pointing to `src/nix/module.nix`.
- Writable disk-backed `/nix/store` overlay (`diskSize = 8192`, `writableStore = true`, `writableStoreUseTmpfs = false`) in `src/nix/vm.nix`.
- Minimal pure-black fleet dashboard in `src/web/` and flake-packaged `dnode` + headless `nixvm` test VM (`09c1e48`).
- Ed25519 node binding flow, WebSocket challenge-response authentication, and 5-second telemetry heartbeats across `dserver` and `dnode` (`7edd4de`).
- `deskix-lib` Ed25519 crypto and protocol definitions plus initial SQLite migration `0001_init.sql` (`507e6d4`).
- Initial monorepo scaffold (`flake.nix`, Cargo workspace, SvelteKit 3 + `shadcn-svelte` SPA, `rust-embed` asset serving).

### Changed
- Migrated `src/nix/vm.nix` to import `./module.nix` instead of duplicating `systemd.services.deskix-node` inline.
- Consolidated repository layout under `src/{nix,sys/{lib,node,server},web}` with `dserver` and `dnode` binary names (`038668a`).
