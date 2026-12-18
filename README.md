# Omashu Camera

[![CI](https://github.com/iachettifederico/omashu-camera/actions/workflows/ci.yml/badge.svg)](https://github.com/iachettifederico/omashu-camera/actions/workflows/ci.yml)

Omashu Camera is a Linux virtual-webcam application: crop, pan, and zoom a physical
camera in a GUI, then expose the result as a YUYV v4l2loopback camera for video-call
apps, OBS, and browsers.

```
/dev/video0 (webcam, MJPEG) → decode → crop/zoom → preview window
                                                  → /dev/video10 (v4l2loopback, YUYV)
```

## Install on NixOS

The flake provides the application and a NixOS module that configures one
`v4l2loopback` device. The following recipe is self-contained for a NixOS flake
configuration.

0. **Binary cache (recommended).** CI pushes every build of `main` to Cachix, so the
   app downloads in seconds instead of compiling for about 6 minutes. Add the cache to
   the NixOS configuration, then rebuild once so the setting is active before the
   app is installed:

   ```nix
   nix.settings = {
     substituters = [ "https://omashu-camera.cachix.org" ];
     trusted-public-keys = [
       "omashu-camera.cachix.org-1:XdsFS6nIdz6hieINZhRTfcOwRSN9JulKvHSBlAOuFy0="
     ];
   };
   ```

   NixOS merges these lists with the defaults (cache.nixos.org stays enabled). Use
   `extra-substituters` / `extra-trusted-public-keys` instead if the configuration
   already sets `substituters` with `lib.mkForce`.

1. Add this input to the `inputs` set in your system flake:

   ```nix
   omashu-camera.url = "github:iachettifederico/omashu-camera";
   ```

   Do **not** add `inputs.nixpkgs.follows = "nixpkgs"` to this input. The cache only
   has builds made with this repository's pinned nixpkgs; following the system nixpkgs
   changes the build hash, so the app would be compiled locally. (Following works, it
   is just slower.)

2. Import the module and enable it in the NixOS configuration. For example, if the
   configuration is defined inline in `flake.nix`:

   ```nix
   nixosConfigurations.hostname = nixpkgs.lib.nixosSystem {
     system = "x86_64-linux";
     specialArgs = { inherit inputs; };
     modules = [
       inputs.omashu-camera.nixosModules.default
       ({ ... }: {
         programs.omashu-camera = {
           enable = true;
           # package = pkgs.omashu-camera; # optional package override
           # videoNr = 10;                 # default virtual device number
           # cardLabel = "Omashu Camera";  # default camera label
         };
       })
     ];
   };
   ```

   `programs.omashu-camera.enable` installs the package, loads `v4l2loopback`, and
   configures it with `devices=1`, `exclusive_caps=1`, the selected `videoNr`, and
   `cardLabel`. Configure v4l2loopback in only one place: another module or existing
   modprobe configuration for it conflicts with this module.

   **Before enabling, remove any existing v4l2loopback setup from the configuration.**
   Search the configuration for `v4l2loopback` and delete those settings (typically
   `config.boot.kernelPackages.v4l2loopback` in `boot.extraModulePackages`,
   `"v4l2loopback"` in `boot.kernelModules`, and an `options v4l2loopback ...` line in
   `boot.extraModprobeConfig`). This module sets all three; NixOS merges lists and
   strings from every module, so leftovers produce a second, conflicting `options` line.
   If the old setup used a different device number or label, carry them over through
   `videoNr` and `cardLabel`.

3. Make the desktop user who will run the app a member of `video` in the NixOS
   configuration (replace `alice` with the user name), then log out and back in after
   the rebuild so the new group membership applies:

   ```nix
   users.users.alice.extraGroups = [ "video" ];
   ```

   Skip this if the user is already in `video` (`id -nG` lists it).

4. Rebuild and switch to the configuration (replace `hostname` and the flake path):

   ```sh
   sudo nixos-rebuild switch --flake /path/to/config#hostname
   ```

5. Reboot once so the new kernel module configuration loads. Alternatively, load it
   now with exactly the same options selected in the NixOS module (the defaults are
   shown here):

   ```sh
   sudo modprobe v4l2loopback devices=1 video_nr=10 card_label="Omashu Camera" exclusive_caps=1
   ```

6. Verify the virtual camera, command, and GUI:

   ```sh
   v4l2-ctl -d /dev/video10 --info
   # Expected: Card type : "Omashu Camera"
   omashu-camera --help
   # Expected: usage/help text listing --input and --output
   omashu-camera
   # Expected: the Omashu Camera window opens and shows the physical camera.
   ```

To uninstall, remove `inputs.omashu-camera.nixosModules.default` and the
`programs.omashu-camera` configuration, run `sudo nixos-rebuild switch --flake
/path/to/config#hostname`, and reboot (or unload the module after no application is
using it). Remove the flake input when no other configuration uses it.

### Checklist for agents installing this

0. Cachix substituter and public key from step 0 configured and active (rebuilt once).
1. Flake input `omashu-camera` added **without** `inputs.nixpkgs.follows`.
2. `inputs.omashu-camera.nixosModules.default` imported and
   `programs.omashu-camera.enable = true;` set.
3. No other `v4l2loopback` settings left in the configuration (`grep -rn v4l2loopback`
   over the configuration only finds the omashu-camera input/module lines).
4. The user is in `video` declaratively.
5. `nixos-rebuild switch --flake ...` succeeded.
6. After a reboot (or the `modprobe` above), `v4l2-ctl -d /dev/video10 --info` shows
   `Card type : Omashu Camera` and `omashu-camera --help` prints the usage.

### Try it without installing

On a Nix-enabled Linux system, build and run the packaged application directly:

```sh
nix run github:iachettifederico/omashu-camera
```

You must still load and configure `v4l2loopback`, and your user must have access to
both video devices.

### Non-NixOS or manual installation

Load v4l2loopback with the same options as the module, build the release binary, and
ensure its GUI runtime libraries are available:

```sh
sudo modprobe v4l2loopback devices=1 video_nr=10 card_label="Omashu Camera" exclusive_caps=1
cargo build --release
./target/release/omashu-camera
```

The build needs Rust, `pkg-config`, and `libclang` (for the v4l bindings). At runtime
winit/wgpu need Wayland, libxkbcommon, Vulkan loader, libGL, X11, Xcursor, Xi, and
Xrandr libraries. Add the user to the `video` group as in the NixOS instructions.

### Troubleshooting

- **`/dev/video10` is missing:** reboot after enabling the module, or run `modprobe`
  with the exact options above. Check `lsmod | grep v4l2loopback` and ensure the
  configured `videoNr` matches the device passed to the app.
- **Permission denied:** add the user to `video`, then log out and back in. Confirm
  the physical input and virtual output device permissions with `ls -l /dev/video*`.
- **v4l2loopback is already configured elsewhere:** the configurations conflict. Set
  `programs.omashu-camera.enable` in only one NixOS configuration, or remove the old
  v4l2loopback modprobe/module configuration before enabling this module.

## Usage

For a development shell:

```sh
nix develop
cargo run --release
```

Options (`cargo run --release -- --help`):

| Option | Default | Meaning |
|---|---|---|
| `--input` | `/dev/video0` | Physical camera |
| `--output` | `/dev/video10` | v4l2loopback device |
| `--width` / `--height` | `1280` / `720` | Capture and output size (width must be even) |
| `--fps` | `30` | Requested frame rate |
| `--palette` | `$XDG_STATE_HOME/omashu_os/theme/current/palette.conf` | omashu_os palette used for the window theme |

## Controls

- The app starts in **Editor** mode: the whole camera frame is visible, with the area outside
  the output region darkened. Drag inside the region to move it, drag anywhere along an edge
  or near a corner (within about 12 px) to resize it, **scroll** to zoom toward the pointer, and **double-click** to reset it.
- Move the pointer over the video to reveal the floating toolbar. Use it to switch between
  **Editor** and **Output** (the exact letterboxed virtual-camera frame), toggle **Mirror**,
  and **Reset** the view. Mirror flips only this in-app preview; it never changes the virtual
  camera. In Output mode, drag to grab-pan: the source point under the pointer moves with it
  until the output region reaches a frame edge. Scroll to zoom toward the pointer; black bars
  are mapped correctly to the output region.
- The side panel retains zoom and pan sliders, a view **Reset**, **Reload theme**, and a source
  thumbnail that outlines the single output region. Click or drag a slider to focus it, then use
  the **Left** and **Right** arrow keys to make point-by-point adjustments.
- View Reset restores only zoom, pan, and crop; it does not change effects or Mirror.
- The status lines show the camera, the virtual camera (in red when it can't be opened;
  the app keeps retrying), and the frame rate.

## Effects

The side panel's **Effects** section enables GPU-only effects for the virtual-camera
output. The GPU adapter is detected automatically: when it is unavailable, the switch
is disabled and the displayed reason explains why. With **Effects off**, frames stay on
the existing CPU crop/zoom/pan pipeline and no per-frame GPU effects work runs.

When enabled, effects run in this order: **Pixelate** groups pixels into configurable
blocks, **Blur** softens the output by a configurable pixel radius, **Black and white**
is an on/off full Rec. 709 grayscale effect, and **Tint** mixes the image toward the selected
color. Each effect has its own toggle and controls; a disabled or no-op effect costs no GPU pass.
**Reset effects** restores each effect's default parameters and turns each one off while leaving
the master Effects switch unchanged.

Effects are applied after crop/fit and before YUYV conversion, so they are visible in
the virtual camera and **Output** mode. In **Editor** mode, the selected output region shows
the effected output content (without its letterbox bars), while the area outside it remains
the raw camera frame under the editing cover.

## Theming

The window follows the active omashu_os preset (`palette.conf`) and re-themes within a
second when you switch presets.

## Tests

```sh
cargo test                      # pure logic: viewport, pixel pipeline, palette
cargo test -- --ignored         # hardware smoke tests (webcam + v4l2loopback)
```

## License

MIT, see [LICENSE](LICENSE).
