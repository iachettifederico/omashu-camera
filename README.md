# Omashu Camera

Crop, pan and zoom your webcam in a GUI, and publish the result as a virtual webcam
("Omashu Camera") that video-call apps, OBS and browsers can select.

```
/dev/video0 (webcam, MJPEG) → decode → crop/zoom → preview window
                                                  → /dev/video10 (v4l2loopback, YUYV)
```

## Requirements

- Linux with the `v4l2loopback` module loaded as `/dev/video10`
  (`options v4l2loopback devices=1 video_nr=10 card_label="Omashu Camera" exclusive_caps=1`).
- Read/write access to the video devices (the `video` group).
- Rust from `rustup` and Nix (the devShell provides libclang and the GUI runtime libraries).

## Run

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
  and **Reset**. Mirror flips only this in-app preview; it never changes the virtual camera.
  In Output mode, drag to pan and scroll to zoom toward the pointer; black bars are mapped
  correctly to the output region.
- The side panel retains zoom and pan sliders, **Reset**, **Reload theme**, and a source
  thumbnail that outlines the single output region.
- The status lines show the camera, the virtual camera (in red when it can't be opened;
  the app keeps retrying), and the frame rate.

## Theming

The window follows the active omashu_os preset (`palette.conf`) and re-themes within a
second when you switch presets.

## Tests

```sh
cargo test                      # pure logic: viewport, pixel pipeline, palette
cargo test -- --ignored         # hardware smoke tests (webcam + v4l2loopback)
```
