{ dnode }:
{ pkgs, ... }:
{
  imports = [ ./module.nix ];

  networking.hostName = "nixvm";
  system.stateVersion = "26.05";

  # Lightweight VM hardware profile (16 GiB host laptop)
  virtualisation.vmVariant = {
    virtualisation = {
      memorySize = 1536;
      cores = 2;
      graphics = false;
      diskSize = 8192;
      writableStore = true;
      writableStoreUseTmpfs = false;
    };

    # Passwordless root on serial console for fast dev testing
    services.getty.autologinUser = "root";
    users.users.root.password = "";
  };

  services.deskix = {
    enable = true;
    package = dnode;
  };

  environment.systemPackages = [
    pkgs.curl
    pkgs.htop
  ];
}
