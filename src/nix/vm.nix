{ dnode }:
{ pkgs, ... }:
{
  networking.hostName = "nixvm";
  system.stateVersion = "26.05";

  # Lightweight VM hardware profile (I'm developing this on a 16 GB laptop)
  virtualisation.vmVariant = {
    virtualisation = {
      memorySize = 1536;
      cores = 2;
      graphics = false;
      diskSize = 4096;
    };

    # Passwordless root on serial console for fast dev testing
    services.getty.autologinUser = "root";
    users.users.root.password = "";
  };

  environment.systemPackages = [
    dnode
    pkgs.curl
    pkgs.htop
  ];

  # Runs dnode service automatically once bound (/var/lib/deskix/node.json exists)
  systemd.services.deskix-node = {
    description = "Deskix Node Service";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    unitConfig.ConditionPathExists = "/var/lib/deskix/node.json";
    serviceConfig = {
      ExecStart = "${dnode}/bin/dnode service --data-dir /var/lib/deskix";
      Restart = "always";
      RestartSec = "5s";
    };
  };
}
