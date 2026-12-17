{
  description = "omashu-camera: GUI virtual webcam with crop, pan and zoom";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      # Libraries winit and wgpu load at runtime with dlopen.
      runtimeLibs = with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        libGL
        xorg.libX11
        xorg.libXcursor
        xorg.libXi
        xorg.libXrandr
      ];
    in
    {
      # The Rust toolchain comes from rustup (`rustup default stable`), not from this shell.
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [ pkg-config clang v4l-utils ];
        # v4l2-sys-mit generates its bindings with bindgen, which needs libclang.
        LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
      };
    };
}
