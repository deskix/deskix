{
  nixpkgs,
  deskix-node ? null,
  hostName ? "nixvm",
  memorySize ? 4096,
  cores ? 6,
  diskSize ? 8192,
  autoBindUrl ? null,
}:
{ lib, pkgs, ... }:
let
  hasDeskix = deskix-node != null;

  cleanHardwareConfig = ''
    { modulesPath, lib, pkgs, ... }: {
      imports = [ (modulesPath + "/virtualisation/qemu-vm.nix") ];
      system.stateVersion = lib.mkDefault "26.05";
      boot.loader.grub.enable = false;
      virtualisation = {
        memorySize = ${toString memorySize};
        cores = ${toString cores};
        graphics = false;
        diskSize = ${toString diskSize};
        writableStore = true;
        writableStoreUseTmpfs = false;
      };
      services.getty.autologinUser = "root";
      users.users.root.password = "";
      nix.settings.experimental-features = [ "nix-command" "flakes" ];
      programs.git.enable = true;
      environment.systemPackages = with pkgs; [ curl htop jq vim ];
    }
  '';
in
{
  imports = lib.optionals hasDeskix [ ./module.nix ];

  config = lib.mkMerge (
    [
      {
        networking.hostName = hostName;
        system.stateVersion = "26.05";

        nix.settings.experimental-features = [
          "nix-command"
          "flakes"
        ];
        nix.registry.nixpkgs.flake = nixpkgs;

        programs.git.enable = true;

        environment.systemPackages = with pkgs; [
          curl
          htop
          jq
          vim
        ];

        # Lightweight VM hardware profile (16 GiB host laptop)
        virtualisation.vmVariant = {
          boot.loader.grub.enable = false;

          virtualisation = {
            inherit memorySize cores diskSize;
            graphics = false;
            writableStore = true;
            writableStoreUseTmpfs = false;
          };

          # Passwordless root on serial console for fast dev testing
          services.getty.autologinUser = "root";
          users.users.root.password = "";
        };
      }
    ]
    ++ lib.optionals (!hasDeskix) [
      {
        virtualisation.vmVariant.system.activationScripts.nixvmHardware = {
          text = ''
            if [ ! -e /etc/nixos/hardware-configuration.nix ] || grep -q 'memorySize = 1536;' /etc/nixos/hardware-configuration.nix; then
              mkdir -p /etc/nixos
              cat <<'EOF' > /etc/nixos/hardware-configuration.nix
            ${cleanHardwareConfig}EOF
            fi
          '';
        };
      }
    ]
    ++ lib.optionals hasDeskix [
      {
        # Embedded so `deskix bind` auto-captures the exact VM hardware profile.
        virtualisation.vmVariant.environment.etc."deskix/hardware.nix".text = ''
          { modulesPath, ... }: {
            imports = [ (modulesPath + "/virtualisation/qemu-vm.nix") ];
            boot.loader.grub.enable = false;
            virtualisation = {
              memorySize = ${toString memorySize};
              cores = ${toString cores};
              graphics = false;
              diskSize = ${toString diskSize};
              writableStore = true;
              writableStoreUseTmpfs = false;
            };
            services.getty.autologinUser = "root";
            users.users.root.password = "";
          }
        '';

        services.deskix.node = {
          enable = true;
          package = deskix-node;
        };

        systemd.services.deskix-auto-bind = lib.mkIf (autoBindUrl != null) {
          description = "Deskix Sandbox Auto-Bind";
          wantedBy = [ "multi-user.target" ];
          after = [ "network-online.target" ];
          wants = [ "network-online.target" ];
          path = [ pkgs.systemd ];
          unitConfig.ConditionPathExists = "!/var/lib/deskix/node.json";
          serviceConfig = {
            Type = "simple";
            ExecStart = "${deskix-node}/bin/deskix bind ${autoBindUrl}";
            Restart = "on-failure";
            RestartSec = "5s";
          };
        };
      }
    ]
  );
}
