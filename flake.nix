{
  description = "omashu-camera: GUI virtual webcam with crop, pan and zoom";

  # Offered to `nix run`/`nix build` users of this flake (Nix asks before trusting it).
  # NixOS installs configure the cache in nix.settings instead (see the README).
  nixConfig = {
    extra-substituters = [ "https://omashu-camera.cachix.org" ];
    extra-trusted-public-keys = [ "omashu-camera.cachix.org-1:XdsFS6nIdz6hieINZhRTfcOwRSN9JulKvHSBlAOuFy0=" ];
  };

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      # Libraries winit and wgpu load at runtime with dlopen.
      runtimeLibs = with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        libGL
        libx11
        libxcursor
        libxi
        libxrandr
      ];
      desktopItem = pkgs.makeDesktopItem {
        name = "omashu-camera";
        desktopName = "Omashu Camera";
        exec = "omashu-camera";
        categories = [ "AudioVideo" "Video" ];
        startupWMClass = "omashu-camera";
      };
      package = pkgs.rustPlatform.buildRustPackage {
        pname = "omashu-camera";
        version = "0.1.0";
        src = ./.;
        cargoLock.lockFile = ./Cargo.lock;

        nativeBuildInputs = with pkgs; [
          pkg-config
          rustPlatform.bindgenHook
          makeWrapper
        ];
        buildInputs = runtimeLibs;

        # Hardware tests are marked #[ignore] and remain skipped by cargo test.
        checkPhase = ''
          runHook preCheck
          cargo test --release
          runHook postCheck
        '';

        postInstall = ''
          install -Dm644 ${desktopItem}/share/applications/omashu-camera.desktop \
            $out/share/applications/omashu-camera.desktop
        '';

        postFixup = ''
          wrapProgram $out/bin/omashu-camera \
            --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath runtimeLibs}
        '';
      };
    in
    {
      # The Rust toolchain comes from rustup (`rustup default stable`), not from this shell.
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [ pkg-config clang v4l-utils ];
        # v4l2-sys-mit generates its bindings with bindgen, which needs libclang.
        LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
      };

      packages.${system} = {
        default = package;
        omashu-camera = package;
      };

      apps.${system}.default = {
        type = "app";
        program = "${package}/bin/omashu-camera";
      };

      nixosModules = rec {
        default = import ./nix/module.nix { inherit package; };
        omashu-camera = default;
      };

      overlays.default = final: _prev: {
        omashu-camera = self.packages.${final.system}.omashu-camera;
      };

      checks.${system}.module-eval =
        let
          evaluated = nixpkgs.lib.nixosSystem {
            inherit system;
            modules = [
              self.nixosModules.default
              {
                system.stateVersion = "25.11";
                programs.omashu-camera.enable = true;
              }
            ];
          };
        in
        assert nixpkgs.lib.hasInfix
          ''options v4l2loopback devices=1 video_nr=10 card_label="Omashu Camera" exclusive_caps=1''
          evaluated.config.boot.extraModprobeConfig;
        pkgs.runCommand "omashu-camera-module-eval" { } "touch $out";
    };
}
