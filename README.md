# Deskix

Open-source fleet management for NixOS workstations and endpoints.

Deskix lets you manage Linux laptops, desktops, and VMs from a single self-hosted web interface without fleet-wide root SSH keys, fragile scripts, or putting secrets into `/nix/store`.

Current version: `v0.3.0` (early release, under active development).

## What it does

- **Zero-password node binding.** Run `dnode bind <server-url>` on a NixOS machine. It generates an Ed25519 keypair, prints a 6-digit code, and waits for you to approve it on the Fleet page. After that, the node connects outbound over WebSocket and sends live CPU, memory, disk, uptime, and generation telemetry.
- **Groups and per-node settings.** Organize machines into groups with a pinned Nix channel (`nixos-26.05`, `nixos-unstable`, or custom). Configure apps (live `nixpkgs` and Flathub search), firewall ports, SSH, garbage collection, boot entry limits, hardware profiles, and custom `.nix` overrides. Node settings inherit from their group unless overridden.
- **Isolated builds and built-in binary cache.** `dserver` evaluates and builds each group or node in its own workspace, signs closures with an Ed25519 org key, and serves them over an authenticated HTTP binary cache (`/cache/*`). Nodes verify signatures before pulling.
- **Dry runs, canary rollouts, and live logs.** Preview configuration diffs and Nix evaluation results before building. Roll out changes to a whole group or selected canary nodes, inspect policy snapshots, and follow build and activation logs in the browser.
- **Automatic rollback.** Live deployments activate with `switch-to-configuration test` and wait for a health confirmation. If activation fails or the node loses contact with `dserver` for 60 seconds, it automatically reverts to the previous generation.
- **RAM-only secrets.** Secrets are encrypted at rest with ChaCha20-Poly1305 in SQLite, sent over WebSocket directly to the node, and written only to `/run/deskix-secrets/` (`tmpfs`, `0400`, root-only). They never enter `deskix-policy.json` or `/nix/store`.
- **Auth and audit logs.** First-run admin setup with Argon2id password hashing, `HttpOnly` session cookies, login rate limiting, password changes, session revocation, and a searchable audit log recording who changed what.

## How it works

Deskix has two binaries:

- **`dserver`**: single Rust binary (Axum + SQLite) with the web UI embedded. Owns policies, builds, signing keys, encrypted secrets, binary cache, and WebSocket connections.
- **`dnode`**: lightweight CLI and systemd service running on each managed NixOS machine. Reports telemetry, pulls signed closures, writes RAM secrets, activates updates, and handles rollbacks.

Policies are stored as structured JSON (`deskix-policy.json`) and read natively by `src/nix/module.nix`. Each node combines three layers: the base `services.deskix` module, the JSON policy from the UI, and the node's own `hardware.nix` (auto-captured on bind) plus optional `custom.nix`.

## Try it locally

You need Nix with flakes enabled.

1. Enter the dev shell:

```sh
nix develop
```

2. Build the web UI and start `dserver`:

```sh
npm --prefix src/web install
npm --prefix src/web run build
cargo run -p deskix-server --bin dserver
```

Open `http://localhost:8080` and create the admin account.

3. In another terminal, start the built-in headless NixOS test VM (`nixvm`):

```sh
nix run .#nixvm
```

4. Inside the VM shell, bind it to your host server (`10.0.2.2` is the host gateway from QEMU):

```sh
dnode bind http://10.0.2.2:8080
```

Approve the matching 6-digit code in the web UI. Once approved, `nixvm` starts `deskix-node` automatically and shows up as online. Exit QEMU with `Ctrl+A` then `X`, or run `poweroff` in the guest.

To test a non-root node directly on your host instead of a VM:

```sh
cargo run -p deskix-node --bin dnode -- bind http://127.0.0.1:8080 --data-dir /tmp/dnode-test
# Approve the request in http://localhost:8080, then:
cargo run -p deskix-node --bin dnode -- service --data-dir /tmp/dnode-test
```

## NixOS module

Import `nixosModules.default` (from `src/nix/module.nix`) and pass the `dnode` package:

```nix
{
  services.deskix = {
    enable = true;
    package = deskix.packages.${pkgs.system}.dnode;
    # policyFile = ./deskix-policy.json;
  };
}
```

## Server configuration

Common environment variables for `dserver`:

- `DESKIX_LISTEN` (default `0.0.0.0:8080`): listen address.
- `DESKIX_DB` (default `deskix.db`): SQLite database path.
- `DESKIX_DATA_DIR` (default `deskix-data`): directory for signing, cache, and secret encryption keys.
- `DESKIX_REPO_DIR` (default `.`): repo path used when evaluating node builds.
- `DESKIX_CACHE_URL`: binary cache URL advertised to nodes.
- `DESKIX_CACHE_KEY_NAME` (default `deskix-1`): Nix cache signing key name.
- `DESKIX_CACHE_TOKEN`: optional admin token for `/cache/*`.
- `DESKIX_SECRETS_KEY`: optional 64-char hex key (32 bytes) overriding `deskix-data/secrets.key`.
- `DESKIX_ADMIN_USER` / `DESKIX_ADMIN_PASSWORD`: optional first-run admin account seeding (password min 8 chars).
- `DESKIX_COOKIE_SECURE`: force `Secure` flag on session cookies (`X-Forwarded-Proto: https` is also respected).
- `DESKIX_FLAKE_REF` / `DESKIX_NIXPKGS_REF` / `DESKIX_NIX_SEARCH_URL`: optional overrides for build and search endpoints.

## Repository layout

```text
deskix/
├── flake.nix / flake.lock
├── Cargo.toml / Cargo.lock
├── LICENSE
├── CHANGELOG.md
└── src/
    ├── nix/
    │   ├── module.nix           # services.deskix NixOS module
    │   └── vm.nix               # Headless QEMU test VM (nixvm)
    ├── sys/
    │   ├── lib/                 # deskix-lib (protocol, policy schema, Ed25519 helpers)
    │   ├── node/                # deskix-node (bin: dnode)
    │   └── server/              # deskix-server (bin: dserver, migrations/)
    └── web/                     # Svelte 5 + SvelteKit 3 static SPA
```

## Next up

- Wire `flatpaks` and GPU/CUDA options in `src/nix/module.nix` (with reboot-aware deployments).
- Organization-wide default policy layer (`Org -> Group -> Node`).
- Package `dserver` and add a `services.deskix-server` NixOS module to `flake.nix`.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
