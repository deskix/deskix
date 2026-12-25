{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.deskix.server;
  listenPort = lib.toInt (lib.last (lib.splitString ":" cfg.listen));
in
{
  options.services.deskix.server = {
    enable = lib.mkEnableOption "Deskix control plane server";

    package = lib.mkOption {
      type = lib.types.package;
      description = "The deskix package (full build with server).";
    };

    listen = lib.mkOption {
      type = lib.types.str;
      default = "0.0.0.0:8080";
      description = "Listen address and port.";
    };

    dataDir = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/deskix-server";
      description = "Directory for keys and build workspaces.";
    };

    dbPath = lib.mkOption {
      type = lib.types.str;
      default = "${cfg.dataDir}/deskix.db";
      description = "SQLite database path.";
    };

    repoDir = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = "Deskix source directory used for NixOS evaluation.";
    };

    flakeRef = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Optional flake ref override (DESKIX_FLAKE_REF).";
    };

    cacheUrl = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Binary cache URL advertised to nodes (DESKIX_CACHE_URL).";
    };

    cookieSecure = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Set Secure attribute on session cookies.";
    };

    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Open listen port in the NixOS firewall.";
    };

    environmentFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = "Optional systemd EnvironmentFile for secrets.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [ listenPort ];

    systemd.services.deskix-server = {
      description = "Deskix Control Plane Server";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      path = [
        config.nix.package
        pkgs.git
        pkgs.coreutils
      ];
      environment =
        {
          DESKIX_LISTEN = cfg.listen;
          DESKIX_DB = cfg.dbPath;
          DESKIX_DATA_DIR = cfg.dataDir;
        }
        // lib.optionalAttrs (cfg.repoDir != null) { DESKIX_REPO_DIR = toString cfg.repoDir; }
        // lib.optionalAttrs (cfg.flakeRef != null) { DESKIX_FLAKE_REF = cfg.flakeRef; }
        // lib.optionalAttrs (cfg.cacheUrl != null) { DESKIX_CACHE_URL = cfg.cacheUrl; }
        // lib.optionalAttrs cfg.cookieSecure { DESKIX_COOKIE_SECURE = "1"; };
      serviceConfig = {
        ExecStartPre = "${pkgs.coreutils}/bin/mkdir -p ${cfg.dataDir}";
        ExecStart = "${cfg.package}/bin/deskix serve";
        WorkingDirectory = cfg.dataDir;
        StateDirectory = lib.mkIf (cfg.dataDir == "/var/lib/deskix-server") "deskix-server";
        EnvironmentFile = lib.mkIf (cfg.environmentFile != null) cfg.environmentFile;
        Restart = "always";
        RestartSec = "5s";
      };
    };
  };
}
