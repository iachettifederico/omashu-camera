{ package }:
{ config, lib, ... }:

let
  cfg = config.programs.omashu-camera;
in
{
  options.programs.omashu-camera = {
    enable = lib.mkEnableOption "Omashu Camera virtual webcam";

    package = lib.mkOption {
      type = lib.types.package;
      default = package;
      description = "The omashu-camera package to install.";
    };

    videoNr = lib.mkOption {
      type = lib.types.ints.unsigned;
      default = 10;
      description = "v4l2loopback video device number used by Omashu Camera.";
    };

    cardLabel = lib.mkOption {
      type = lib.types.str;
      default = "Omashu Camera";
      description = "v4l2loopback card label shown to video applications.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    boot.extraModulePackages = [ config.boot.kernelPackages.v4l2loopback ];
    boot.kernelModules = [ "v4l2loopback" ];
    # If the host already configures v4l2loopback, the two configurations must not conflict.
    boot.extraModprobeConfig = ''
      options v4l2loopback devices=1 video_nr=${toString cfg.videoNr} card_label="${cfg.cardLabel}" exclusive_caps=1
    '';
  };
}
