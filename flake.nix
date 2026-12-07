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
    in
    {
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
          echo "Deskix dev shell ready: $(rustc --version) | node $(node --version)"
        '';
      };
    };
}
