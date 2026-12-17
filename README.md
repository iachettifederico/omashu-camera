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

- Move the pointer over the video to reveal its toolbar. Choose **Move/Zoom** to **drag**
  to pan, **scroll** to zoom toward the pointer, and **double-click** to reset the view.
- Choose **Crop** to edit directly on the video: it shows the whole source with the outside
  darkened. Drag inside the crop to move it, drag any of its eight handles to resize it, or
  drag outside it to draw a new crop. The toolbar **Reset** clears both crop and view.
- The side panel retains zoom and pan sliders, a **Reset** button, and a source thumbnail that
  outlines both the crop and the visible area.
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
