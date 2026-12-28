{
  description = "Deskix";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
  };

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      lib = pkgs.lib;

      deskix-web = pkgs.buildNpmPackage {
        pname = "deskix-web";
        version = "0.3.0";
        src = ./src/web;
        npmDepsHash = "sha256-4Y1EKzrtgaBVvdQHarVzA55CQORT+9fbKdwne9smqWU=";
        installPhase = ''
          runHook preInstall
          mkdir -p "$out"
          cp -r build/* "$out/"
          runHook postInstall
        '';
      };

      nodeSrc = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          ./Cargo.toml
          ./Cargo.lock
          ./src/sys
        ];
      };

      deskix-node = pkgs.rustPlatform.buildRustPackage {
        pname = "deskix-node";
        version = "0.3.0";
        src = nodeSrc;
        cargoLock.lockFile = ./Cargo.lock;
        cargoBuildFlags = [
          "-p"
          "deskix-node"
          "--no-default-features"
        ];
        cargoTestFlags = [
          "-p"
          "deskix-lib"
          "-p"
          "deskix-node"
          "--no-default-features"
        ];
        meta.mainProgram = "deskix";
      };

      deskix = pkgs.rustPlatform.buildRustPackage {
        pname = "deskix";
        version = "0.3.0";
        src = ./.;
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = [ pkgs.pkg-config ];
        buildInputs = [ pkgs.sqlite ];
        preBuild = ''
          mkdir -p src/web/build
          cp -r ${deskix-web}/* src/web/build/
        '';
        cargoBuildFlags = [
          "-p"
          "deskix-node"
        ];
        cargoTestFlags = [
          "--workspace"
        ];
        meta.mainProgram = "deskix";
      };

      mkVm =
        args:
        nixpkgs.lib.nixosSystem {
          inherit system;
          modules = [
            (import ./src/nix/vm.nix ({ inherit nixpkgs; } // args))
          ];
        };

      sandboxWs1 = mkVm {
        inherit deskix-node;
        hostName = "ws-1";
        memorySize = 1280;
        cores = 2;
        autoBindUrl = "http://10.0.2.2:8080";
      };

      sandboxWs2 = mkVm {
        inherit deskix-node;
        hostName = "ws-2";
        memorySize = 1280;
        cores = 2;
        autoBindUrl = "http://10.0.2.2:8080";
      };
    in
    {
      packages.${system} = {
        default = deskix;
        inherit deskix deskix-node deskix-web;
      };

      nixosModules = {
        node =
          { pkgs, lib, ... }:
          {
            imports = [ ./src/nix/module.nix ];
            services.deskix.node.package = lib.mkDefault self.packages.${pkgs.stdenv.hostPlatform.system}.deskix-node;
          };

        server =
          { pkgs, lib, ... }:
          {
            imports = [ ./src/nix/server.nix ];
            services.deskix.server.package = lib.mkDefault self.packages.${pkgs.stdenv.hostPlatform.system}.deskix;
            services.deskix.server.repoDir = lib.mkDefault self;
          };

        default = {
          imports = [
            self.nixosModules.node
            self.nixosModules.server
          ];
        };
      };

      nixosConfigurations = {
        nixvm = mkVm { };
        sandbox-ws-1 = sandboxWs1;
        sandbox-ws-2 = sandboxWs2;
      };

      apps.${system} = {
        default = {
          type = "app";
          program = toString (
            pkgs.writeShellScript "deskix-app" ''
              if [ -z "''${DESKIX_REPO_DIR:-}" ] && [ ! -f "$PWD/src/nix/module.nix" ]; then
                export DESKIX_REPO_DIR="${self}"
              fi
              exec ${deskix}/bin/deskix "$@"
            ''
          );
        };

        nixvm = {
          type = "app";
          program = toString (
            pkgs.writeShellScript "run-nixvm" ''
              set -euo pipefail
              export NIX_DISK_IMAGE="$PWD/nixvm.qcow2"
              if [ "''${1:-}" = "--reset" ]; then
                echo "Resetting $NIX_DISK_IMAGE"
                rm -f "$NIX_DISK_IMAGE"
              fi
              echo "Starting clean-slate nixvm (no Deskix preinstalled)"
              echo "  Disk : $NIX_DISK_IMAGE (pass -- --reset to wipe)"
              echo "  Exit : Ctrl+A then X"
              exec ${self.nixosConfigurations.nixvm.config.system.build.vm}/bin/run-*-vm
            ''
          );
        };

        sandbox = {
          type = "app";
          program = toString (
            pkgs.writeShellScript "run-deskix-sandbox" ''
              set -euo pipefail
              SANDBOX_DIR="$PWD/.deskix-sandbox"
              if [ "''${1:-}" = "--reset" ]; then
                echo "Resetting $SANDBOX_DIR"
                rm -rf "$SANDBOX_DIR"
              fi
              mkdir -p "$SANDBOX_DIR/data"

              REPO_DIR="${self}"
              if [ -f "$PWD/flake.nix" ] && [ -f "$PWD/src/nix/module.nix" ]; then
                REPO_DIR="$PWD"
              fi

              export DESKIX_LISTEN="0.0.0.0:8080"
              export DESKIX_DB="$SANDBOX_DIR/deskix.db"
              export DESKIX_DATA_DIR="$SANDBOX_DIR/data"
              export DESKIX_REPO_DIR="$REPO_DIR"
              export DESKIX_ADMIN_USER="''${DESKIX_ADMIN_USER:-admin}"
              export DESKIX_ADMIN_PASSWORD="''${DESKIX_ADMIN_PASSWORD:-deskix-demo}"

              SRV_PID=""
              WS1_PID=""
              WS2_PID=""

              cleanup() {
                trap - INT TERM EXIT
                echo ""
                echo "Stopping Deskix sandbox..."
                for pid in "$WS2_PID" "$WS1_PID" "$SRV_PID"; do
                  if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
                    kill "$pid" 2>/dev/null || true
                  fi
                done
                wait 2>/dev/null || true
              }
              trap cleanup INT TERM EXIT

              ${deskix}/bin/deskix serve >"$SANDBOX_DIR/server.log" 2>&1 &
              SRV_PID=$!

              for _ in $(seq 1 50); do
                if ${pkgs.curl}/bin/curl -sf http://127.0.0.1:8080/api/health >/dev/null; then
                  break
                fi
                sleep 0.2
              done

              NIX_DISK_IMAGE="$SANDBOX_DIR/ws-1.qcow2" \
                ${sandboxWs1.config.system.build.vm}/bin/run-*-vm \
                </dev/null >"$SANDBOX_DIR/ws-1.log" 2>&1 &
              WS1_PID=$!

              NIX_DISK_IMAGE="$SANDBOX_DIR/ws-2.qcow2" \
                ${sandboxWs2.config.system.build.vm}/bin/run-*-vm \
                </dev/null >"$SANDBOX_DIR/ws-2.log" 2>&1 &
              WS2_PID=$!

              echo "Deskix sandbox running"
              echo "  UI      : http://localhost:8080"
              echo "  Login   : $DESKIX_ADMIN_USER / $DESKIX_ADMIN_PASSWORD"
              echo "  Nodes   : ws-1, ws-2 (auto-binding via http://10.0.2.2:8080)"
              echo "  Logs    : $SANDBOX_DIR/{server,ws-1,ws-2}.log"
              echo "  Reset   : nix run .#sandbox -- --reset"
              echo "Press Ctrl+C to stop server and VMs."

              wait "$SRV_PID"
            ''
          );
        };
      };

      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          rustc
          cargo
          rust-analyzer
          clippy
          rustfmt
          pkg-config
          sqlite
          nodejs
          qemu_kvm
        ];

        shellHook = ''
          echo "Nix dev shell ready: $(rustc --version) | node $(node --version)"
        '';
      };
    };
}
