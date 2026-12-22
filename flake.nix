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

      dnode = pkgs.rustPlatform.buildRustPackage {
        pname = "deskix-node";
        version = "0.1.0";
        src = ./.;
        cargoLock.lockFile = ./Cargo.lock;
        cargoBuildFlags = [
          "-p"
          "deskix-node"
        ];
        cargoTestFlags = [
          "-p"
          "deskix-lib"
          "-p"
          "deskix-node"
        ];
      };
    in
    {
      packages.${system} = {
        inherit dnode;
      };

      nixosModules.default = ./src/nix/module.nix;

      nixosConfigurations.nixvm = nixpkgs.lib.nixosSystem {
        inherit system;
        modules = [
          (import ./src/nix/vm.nix { inherit dnode; })
        ];
      };

      apps.${system}.nixvm = {
        type = "app";
        program = toString (
          pkgs.writeShellScript "run-nixvm" ''
            set -euo pipefail
            export NIX_DISK_IMAGE="$PWD/nixvm.qcow2"
            echo "Starting headless nixvm"
            echo "Press Ctrl+A then X to exit"
            exec ${self.nixosConfigurations.nixvm.config.system.build.vm}/bin/run-*-vm
          ''
        );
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
