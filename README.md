# Deskix

Open-source, declarative Linux workstation and endpoint management powered by NixOS.

> **Status:** Early development (`v0.1.0` in progress). Currently supports Ed25519 node binding, authenticated WebSocket telemetry, a minimal web dashboard embedded in `dserver`, and the base `services.deskix` NixOS module. Policy builds, built-in binary caching, RAM-backed secrets, and automatic rollback are next on the roadmap.

## Architecture

- **`dserver`** (`src/sys/server`, package `deskix-server`) — Control plane binary built with Axum, SQLite (WAL via SQLx), and `rust-embed` serving the static SPA from `src/web/build/`.
- **`dnode`** (`src/sys/node`, package `deskix-node`) — Node CLI and background daemon (`dnode bind`, `dnode service`).
- **`deskix-lib`** (`src/sys/lib`, package `deskix-lib`) — Shared protocol DTOs and Ed25519 crypto helpers.
- **`src/nix/`** — `services.deskix` NixOS module (`module.nix`) consuming structured JSON policy (`deskix-policy.json`) and the headless QEMU test VM (`vm.nix`).
- **`src/web/`** — Svelte 5 + SvelteKit 3 SPA (`@sveltejs/adapter-static`, Tailwind v4, `shadcn-svelte`).

## Repository Layout

```text
deskix/
├── flake.nix / flake.lock
├── Cargo.toml / Cargo.lock
├── LICENSE
├── CHANGELOG.md
└── src/
    ├── nix/
    │   ├── module.nix           # services.deskix NixOS module
    │   └── vm.nix               # Headless nixvm config with writable store overlay
    ├── sys/
    │   ├── lib/                 # deskix-lib
    │   ├── node/                # deskix-node (bin: dnode)
    │   └── server/              # deskix-server (bin: dserver, migrations/)
    └── web/                     # Static dashboard SPA
```

## Development

Commands below use [fish](https://fishshell.com/).

Enter the pinned dev shell:

```fish
nix develop -c fish
```

Build the frontend and start `dserver`:

```fish
cd src/web
npm install
npm run build
cd ../..
cargo run -p deskix-server --bin dserver
```

Environment defaults for `dserver`:
- `DESKIX_DB=deskix.db`
- `DESKIX_LISTEN=0.0.0.0:8080`

Bind and run a local node (non-root dev example):

```fish
cargo run -p deskix-node --bin dnode -- bind --server http://127.0.0.1:8080 --data-dir /tmp/dnode-test
# Approve the bind request in http://localhost:8080, then:
cargo run -p deskix-node --bin dnode -- service --data-dir /tmp/dnode-test
```

Boot the local headless test VM (`nixvm`, reaches host `dserver` at `http://10.0.2.2:8080`):

```fish
nix run .#nixvm
```

Exit headless QEMU with `Ctrl+A` then `X`, or run `poweroff` inside the guest.

## Using the NixOS Module

Import `nixosModules.default` (or `src/nix/module.nix`) and pass your `dnode` package:

```nix
{
  services.deskix = {
    enable = true;
    package = deskix.packages.${pkgs.system}.dnode;
    # policyFile = ./deskix-policy.json;
  };
}
```

## Roadmap

- Control-plane policy merging, isolated per-node evaluation/builds, closure signing, and integrated HTTP binary cache.
- Node-side signature verification, RAM-only secrets in `/run/deskix-secrets/`, and 60s/120s dead-man's-switch auto-rollback.
- Web configurator for apps, networking/SSH, stability, secrets, generations, and live build/activation logs.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
