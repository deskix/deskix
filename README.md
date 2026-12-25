# Deskix

Open-source fleet management for NixOS workstations and endpoints.

Deskix lets you manage Linux laptops, desktops, and VMs from a single self-hosted web interface.

Current version: `v0.3.0` (early release, under active development).

## Try it out

Requires Nix with flakes enabled.

### 1. 1-command virtual fleet sandbox (server + 2 VMs)

Starts an isolated `deskix serve` instance plus two headless NixOS QEMU nodes (`ws-1` and `ws-2`) that automatically request binding:

```sh
nix run github:deskix/deskix#sandbox
```

Open `http://localhost:8080`, sign in with `admin` / `deskix-demo`, and approve `ws-1` and `ws-2` on the Fleet page. State lives in `.deskix-sandbox/`. Pass `-- --reset` to wipe the sandbox and start fresh, or press `Ctrl+C` to stop the server and both VMs cleanly.

### 2. Run the server standalone

```sh
nix run github:deskix/deskix -- serve
```

Open `http://localhost:8080` and create an admin account.

### 3. Boot a clean-slate NixOS VM and bind it

Starts a headless NixOS VM with flakes enabled and no Deskix preinstalled (seeded with `/etc/nixos/hardware-configuration.nix`):

```sh
nix run github:deskix/deskix#nixvm
# or wipe disk first:
nix run github:deskix/deskix#nixvm -- --reset
```

Inside `nixvm`, bind it to your host server (`10.0.2.2` is the host gateway from QEMU) either directly with the CLI or declaratively with the NixOS module.

**Option A: direct CLI**

```sh
nix run github:deskix/deskix#deskix-node -- bind http://10.0.2.2:8080
# Approve the 6-digit code in http://localhost:8080, then:
nix run github:deskix/deskix#deskix-node -- service
```

**Option B: declarative NixOS flake**

```sh
cat <<'EOF' > /etc/nixos/flake.nix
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
EOF

nixos-rebuild test --flake /etc/nixos#nixvm
deskix bind http://10.0.2.2:8080
```

Approve the 6-digit code in `http://localhost:8080`. `deskix-node.service` starts automatically and reports live telemetry. Exit QEMU with `Ctrl+A` then `X`, or run `poweroff` in the guest.

## What it does

- **Zero-password node binding.** Run `deskix bind <server-url>` on a NixOS machine. It generates an Ed25519 keypair, prints a 6-digit code, and waits for you to approve it on the Fleet page. After that, the node connects outbound over WebSocket and sends live CPU, memory, disk, uptime, and generation telemetry.
- **Org -> Group -> Node inheritance and channel pinning.** Define company-wide defaults at the Org level (apps, firewall, SSH, GC, boot limits, `org-custom.nix`, default Nix channel, and org secrets) and override only what differs per group or per node. Groups inherit the Org channel by default or pin to another branch or exact 40-character `nixpkgs` commit hash.
- **Isolated builds and built-in binary cache.** The server evaluates and builds each group or node in its own workspace, signs closures with an Ed25519 org key, and serves them over an authenticated HTTP binary cache (`/cache/*`). Nodes verify signatures before pulling.
- **Dry runs, canary rollouts, and live logs.** Preview configuration diffs and Nix evaluation results before building. Roll out changes to a whole group or selected canary nodes, inspect policy snapshots, and follow build and activation logs in the browser.
- **Automatic rollback.** Live deployments activate with `switch-to-configuration test` and wait for a health confirmation. If activation fails or the node loses contact with the server for 60 seconds, it automatically reverts to the previous generation.
- **RAM-only secrets.** Secrets are encrypted at rest with ChaCha20-Poly1305 in SQLite, sent over WebSocket directly to the node, and written only to `/run/deskix-secrets/` (`tmpfs`, `0400`, root-only). They never enter `deskix-policy.json` or `/nix/store`.
- **Auth, revocation, and audit logs.** First-run admin setup with Argon2id password hashing, `HttpOnly` session cookies, login rate limiting, password changes, session revocation, revoked-key denylisting (wipes RAM secrets and local binding on revoke, blocks re-bind until cleared), and a searchable audit log recording who changed what.

## How it works

Deskix ships as a single **`deskix`** binary:

- **`deskix serve`**: control plane server (Axum + SQLite) with the web UI embedded. Owns policies, builds, signing keys, encrypted secrets, binary cache, and WebSocket connections.
- **`deskix bind <url>` / `deskix service` / `deskix rollback`**: node CLI and systemd service running on each managed NixOS machine.

Internally, `flake.nix` provides two builds of the same `deskix` binary:
- `packages.default` (`deskix`): full binary with `serve`, `bind`, `service`, and `rollback`.
- `packages.deskix-node`: lean endpoint build (same `deskix` binary name, compiled without the embedded web UI or server dependencies) so UI edits never invalidate managed node closures.

Policies are stored as structured JSON (`deskix-policy.json`) and read natively by `src/nix/module.nix`. Each node combines the base `services.deskix.node` module, the merged `Org -> Group -> Node` JSON policy, its own `hardware.nix` (auto-captured on bind), and optional `org-custom.nix` / `group-custom.nix` / `custom.nix` overrides.

## Develop from source

```sh
nix develop -c fish
npm --prefix src/web install
npm --prefix src/web run build
cargo run -p deskix-node -- serve
```

To test a non-root node directly on your host instead of a VM:

```sh
cargo run -p deskix-node -- bind http://127.0.0.1:8080 --data-dir /tmp/deskix-test
# Approve the request in http://localhost:8080, then:
cargo run -p deskix-node -- service --data-dir /tmp/deskix-test
```

## NixOS modules

Import `deskix.nixosModules.default` and enable the role you need. Both options work on the same machine or on separate hosts:

```nix
# Control plane server
{
  imports = [ deskix.nixosModules.default ];

  services.deskix.server = {
    enable = true;
    openFirewall = true;
    # cookieSecure = true; # when behind HTTPS
  };
}
```

```nix
# Managed workstation / endpoint
{
  imports = [ deskix.nixosModules.default ];

  services.deskix.node.enable = true;
}
```

The module automatically selects the full `deskix` package for `server` and the lean `deskix-node` build for `node`. Non-flake users can import `src/nix/module.nix` or `src/nix/server.nix` directly and pass `package`.

## Server configuration

Common environment variables for `deskix serve`:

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

## Next up

- Wire `flatpaks` and GPU/CUDA options in `src/nix/module.nix` (with reboot-aware deployments).
- Blank-metal USB/PXE installer ISO (`nixos-facter` + `disko` LUKS2/TPM2).
- Bootloader-backed VM rollback tests (`vmVariantWithBootloader`).

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
