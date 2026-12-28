# Deskix

Open-source fleet management for NixOS workstations and endpoints.

Total control over Linux laptops, desktops, and VMs from one web interface.

Current version: `v0.3.0` (early release, under active development).

https://github.com/user-attachments/assets/0aad00f3-4ee2-443f-b0a2-969112700fa5

## Try it out

Requires Nix with flakes enabled.

### Sandbox

Runs `deskix serve` and 2 headless NixOS VMs (`ws-1`, `ws-2`):

```sh
nix run github:deskix/deskix#sandbox
```

Open `http://localhost:8080`, sign in with `admin` / `deskix-demo`, and approve both nodes. Pass `-- --reset` to wipe `.deskix-sandbox/`.

### Server

```sh
nix run github:deskix/deskix -- serve
```

Open `http://localhost:8080` and create an admin account.

### Test VM

Boots a clean NixOS VM (`nixvm`) with no Deskix preinstalled:

```sh
nix run github:deskix/deskix#nixvm
```

Pass `-- --reset` to wipe `nixvm.qcow2`. Exit QEMU with `Ctrl+A` then `X`.

Inside `nixvm`, bind to your host server (`10.0.2.2:8080`):

**CLI:**

```sh
nix run github:deskix/deskix#deskix-node -- bind http://10.0.2.2:8080
nix run github:deskix/deskix#deskix-node -- service
```

**Declarative (`/etc/nixos/flake.nix`):**

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    deskix.url = "github:deskix/deskix";
  };

  outputs = { self, nixpkgs, deskix }: {
    nixosConfigurations.nixvm = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./hardware-configuration.nix
        deskix.nixosModules.default
        {
          networking.hostName = "nixvm";
          services.deskix.node.enable = true;
        }
      ];
    };
  };
}
```

```sh
nixos-rebuild test --flake /etc/nixos#nixvm
deskix bind http://10.0.2.2:8080
```

## Features

- **Zero-password binding.** Each node generates an Ed25519 keypair, prints a 6-digit code, and connects outbound over WebSocket once approved. No fleet-wide root SSH keys.
- **Live telemetry.** Reports CPU, memory, disk usage, uptime, and active NixOS generation every 5 seconds.
- **Org -> Group -> Node inheritance.** Set defaults once at the Org level and override only what differs per group or per node. Lists (apps, ports) combine; single settings and secrets follow `Node > Group > Org`.
- **Channel pinning.** Groups inherit the Org Nix channel by default, or pin to another branch (e.g. `nixos-unstable`) or an exact 40-character `nixpkgs` commit hash.
- **Isolated builds & binary cache.** Each target evaluates in its own workspace, gets signed with the org Ed25519 key, and is served over `/cache/*`.
- **Dry runs & canary rollouts.** Preview config diffs and Nix evaluation errors before building. Deploy to a full group or selected canary nodes, with live build and activation logs.
- **Automatic rollback.** Activations run under a 60-second health check. Failed switches or lost server connectivity automatically revert to the previous generation.
- **RAM-only secrets.** Encrypted at rest in SQLite, pushed over WebSocket, and written strictly to `/run/deskix-secrets/` (`tmpfs`, `0400`, root-only).
- **Auth, revocation & audit logs.** Argon2id admin accounts, `HttpOnly` session cookies, login rate limiting, revoked-key denylisting, and searchable audit history.

## Architecture

### Binary & flake builds

Deskix ships as a single **`deskix`** binary with 4 subcommands:

- `deskix serve`: control plane server (Axum + SQLite) with the Svelte web UI embedded.
- `deskix bind <url>`: requests binding and saves identity + server public keys.
- `deskix service`: background daemon managing WebSocket sync, secrets, deployments, and rollbacks.
- `deskix rollback`: triggers a local rollback to the previous NixOS generation.

`flake.nix` exposes two builds of the same binary name:

- `packages.default` (`deskix`): full build including the server and embedded web UI.
- `packages.deskix-node`: lean endpoint build compiled with `--no-default-features` (no web assets, SQLite, or Axum). Web UI changes never force managed nodes to rebuild.

### Policy merge layers

Rust never generates `.nix` code via string templates. Instead, `deskix serve` merges `Org -> Group -> Node` settings into a structured **`deskix-policy.json`**, read natively by `src/nix/module.nix` via `builtins.fromJSON`.

Each build combines:

1. `src/nix/module.nix` (`services.deskix.node` defaults and self-preserving `deskix-node.service`).
2. `deskix-policy.json` (apps resolved via `lib.attrByPath` with readable errors for unknown packages).
3. `hardware.nix` (auto-captured on bind from `/etc/deskix/hardware.nix` or `/etc/nixos/hardware-configuration.nix`; deploys are blocked while empty or placeholder).
4. Optional `org-custom.nix`, `group-custom.nix`, and `custom.nix` overrides applied in that order.

### Deploy & rollback flow

1. `deskix serve` evaluates and builds in an isolated per-job workspace, indexes managed store paths, and signs the closure path with the org Ed25519 key (`signing.key`).
2. The server sends `DeployCommand` over WebSocket. Sleeping or offline nodes reconcile `desired_store_path` when they reconnect.
3. The node verifies the Ed25519 signature against its pinned `signing_pub` before pulling anything.
4. It pulls the closure from `/cache/*` using `nix copy --option require-sigs true` and a per-node token. `.narinfo` signatures are signed dynamically with `cache.key`.
5. Activation runs `switch-to-configuration test` with a systemd sleep inhibitor and writes `/var/lib/deskix/probation.json`.
6. If the node reaches the server's health endpoint within 60 seconds, it promotes the generation via `boot` and sends `HealthAck`. On failure or timeout, it reverts to the previous generation and sends `RollbackAlert`.

### Secrets & revocation

Secrets bypass `deskix-policy.json` and `/nix/store` completely (since `/nix/store` is world-readable). They are encrypted at rest with ChaCha20-Poly1305 in SQLite, merged in `org -> group -> node` order, sent over WebSocket, and written atomically to `/run/deskix-secrets/` (`0700` dir, `0400` files, `/proc/mounts` `tmpfs` check).

Unbinding a node in the UI:

- Deletes its pending bindings and node-scoped secrets in SQLite.
- Adds its Ed25519 public key to `revoked_keys` (blocking re-bind with `403` until cleared in **Audit -> Revoked Keys**).
- Sends `Revoke` to the live socket (or on reconnect if offline). The node wipes `/run/deskix-secrets/`, removes `node.json`, keeps `node.key`, and exits without reconnecting.

## NixOS modules

Import `deskix.nixosModules.default` and enable the role you need. Both work on separate machines or on the same host:

```nix
# Server
{
  imports = [ deskix.nixosModules.default ];

  services.deskix.server = {
    enable = true;
    openFirewall = true;
    # cookieSecure = true; # enable behind HTTPS
  };
}
```

```nix
# Node
{
  imports = [ deskix.nixosModules.default ];

  services.deskix.node.enable = true;
}
```

The module automatically selects `packages.deskix` for `server` and the lean `packages.deskix-node` for `node`. Non-flake users can import `src/nix/module.nix` or `src/nix/server.nix` directly and set `package`.

Key server module options (`services.deskix.server`): `listen`, `dataDir`, `dbPath`, `repoDir`, `flakeRef`, `cacheUrl`, `cookieSecure`, `openFirewall`, and `environmentFile`.

## Server configuration

Environment variables for `deskix serve`:

| Variable | Default | Purpose |
| --- | --- | --- |
| `DESKIX_LISTEN` | `0.0.0.0:8080` | Bind address and port |
| `DESKIX_DB` | `deskix.db` | SQLite database path |
| `DESKIX_DATA_DIR` | `deskix-data` | Signing, cache, and secret encryption keys |
| `DESKIX_REPO_DIR` | auto | Repo directory used for NixOS evaluations (flake source in `nix run` / NixOS module, `.` from source) |
| `DESKIX_CACHE_URL` | auto | Override binary cache URL advertised to nodes (defaults to `<server-url>/cache`) |
| `DESKIX_CACHE_KEY_NAME` | `deskix-1` | Nix cache signing key name |
| `DESKIX_CACHE_TOKEN` | none | Optional admin token for `/cache/*` |
| `DESKIX_SECRETS_KEY` | generated | Optional 64-char hex key (32 bytes) overriding `secrets.key` |
| `DESKIX_ADMIN_USER` | none | Optional first-run admin username |
| `DESKIX_ADMIN_PASSWORD` | none | Optional first-run admin password (min 8 chars) |
| `DESKIX_COOKIE_SECURE` | `false` | Force `Secure` cookie flag (`X-Forwarded-Proto: https` also works) |
| `DESKIX_FLAKE_REF` | auto | Override flake ref used during evaluation |
| `DESKIX_NIXPKGS_REF` | auto | Override nixpkgs ref for offline package search fallback |
| `DESKIX_NIX_SEARCH_URL` | `search.nixos.org` | Override NixOS package search backend |

## Develop from source

```sh
nix develop -c fish
npm --prefix src/web install
npm --prefix src/web run build
cargo run -p deskix-node -- serve
```

Non-root node test on the same host:

```sh
cargo run -p deskix-node -- bind http://127.0.0.1:8080 --data-dir /tmp/deskix-test
cargo run -p deskix-node -- service --data-dir /tmp/deskix-test
```

## Roadmap

- Wire `flatpaks` and GPU/CUDA options in `src/nix/module.nix` (with reboot-aware deployments).
- Blank-metal USB/PXE installer ISO (`nixos-facter` + `disko` LUKS2/TPM2).
- Bootloader-backed VM rollback tests (`vmVariantWithBootloader`).

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
