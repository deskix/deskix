{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.deskix.node;

  policy =
    if cfg.policyFile != null then
      builtins.fromJSON (builtins.readFile cfg.policyFile)
    else
      { };

  resolvePackage =
    name:
    let
      parts = lib.splitString "." name;
      resolved = lib.attrByPath parts null pkgs;
    in
    if resolved == null then
      throw "Deskix: unknown nixpkgs package '${name}'"
    else
      resolved;

  stability = policy.stability or { };
  gcOlderThan = stability.gcOlderThan or "7d";
  configurationLimit = stability.configurationLimit or 10;

  hasFirewall = policy ? network && policy.network ? firewall;
  fw = if hasFirewall then policy.network.firewall else { };

  hasSsh = policy ? ssh;
  ssh = if hasSsh then policy.ssh else { };
in
{
  options.services.deskix.node = {
    enable = lib.mkEnableOption "Deskix managed node service";

    package = lib.mkOption {
      type = lib.types.package;
      description = "The deskix package (node build).";
    };

    dataDir = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/deskix";
      description = "Directory containing node identity and state files.";
    };

    policyFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = "Path to a Deskix-generated deskix-policy.json file.";
    };
  };

  config = lib.mkIf cfg.enable {
    networking.hostName = lib.mkIf (policy ? hostname && policy.hostname != null) (
      lib.mkDefault policy.hostname
    );

    networking.firewall = lib.mkIf hasFirewall {
      enable = lib.mkIf (fw ? enable) (lib.mkDefault fw.enable);
      # Avoid lib.mkDefault on list options: NixOS modules define [] at default priority,
      # which silently drops mkDefault entries during list merging.
      allowedTCPPorts = lib.mkIf (fw ? allowedTCPPorts) fw.allowedTCPPorts;
      allowedUDPPorts = lib.mkIf (fw ? allowedUDPPorts) fw.allowedUDPPorts;
    };

    services.openssh = lib.mkIf hasSsh {
      enable = lib.mkIf (ssh ? enable) (lib.mkDefault ssh.enable);
      settings.PasswordAuthentication = lib.mkIf (ssh ? passwordAuthentication) (
        lib.mkDefault ssh.passwordAuthentication
      );
    };

    # Always retain deskix in systemPackages alongside policy-declared apps.
    environment.systemPackages = [ cfg.package ] ++ map resolvePackage (policy.apps or [ ]);

    nix.gc = {
      automatic = lib.mkDefault true;
      dates = lib.mkDefault "weekly";
      options = lib.mkDefault "--delete-older-than ${gcOlderThan}";
    };

    boot.loader.systemd-boot.configurationLimit = lib.mkDefault configurationLimit;
    boot.loader.grub.configurationLimit = lib.mkDefault configurationLimit;

    # Avoid upstream dbus-broker-37 + systemd-260 Type=notify-reload 90s hang during
    # switch-to-configuration reloads by using synchronous D-Bus ReloadConfig.
    systemd.services.dbus-broker.serviceConfig =
      lib.mkIf (config.services.dbus.implementation == "broker") {
        Type = lib.mkDefault "notify";
        ExecReload = lib.mkDefault "${pkgs.systemd}/bin/busctl call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig";
        TimeoutStartSec = lib.mkDefault "15s";
      };

    # Self-preserving daemon unit: stays present across every Deskix switch.
    systemd.services.deskix-node = {
      description = "Deskix Node Service";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      path =
        [
          config.nix.package
          pkgs.systemd
          pkgs.coreutils
          pkgs.iptables
        ]
        ++ lib.optional config.networking.nftables.enable pkgs.nftables;
      unitConfig.ConditionPathExists = "${cfg.dataDir}/node.json";
      serviceConfig = {
        ExecStart = "${cfg.package}/bin/deskix service --data-dir ${cfg.dataDir}";
        KillMode = "process";
        Restart = "always";
        RestartSec = "5s";
      };
    };
  };
}
