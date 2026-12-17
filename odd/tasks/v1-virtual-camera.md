# v1 virtual camera

GUI app that reads the physical webcam, applies crop/pan/zoom, and publishes the
result as a v4l2loopback virtual webcam other apps can use. Rust + egui/eframe (wgpu),
themed from the omashu_os palette. Filters are a later phase.

## Specs

- S1: The app can "take hold of my camera/capture device and modify it's output, for example crop, move, add zoom".
- S2: "this should be a gui application".
- S3: Toolkit: "check ~/omashu_os to see what am I using in my ui and choose the toolkit that adapts better to it". Decision: egui/eframe, themed from `~/.local/state/omashu_os/theme/current/palette.conf`.
- S4: Approved v1 scope ("yes, implement it" to this proposal):
  1. "Capture `/dev/video0` as MJPEG 1280×720 at 30 fps."
  2. "Crop, pan and zoom in the preview: drag to pan, scroll to zoom, plus sliders and a reset button."
  3. "Write the result to the "Omashu Camera" device at `/dev/video10`."
  4. "Theme the app from your palette, with live reload."
- S5: Non-goal for v1: "maybe add some filters later".

## Tasks

- T1 [S1-S4] Scaffold: git, Cargo project, Nix devShell (libclang, GUI runtime libs), deps build. Route: inline. Commit: da64fb1
- T2 [S1, S4.2] Viewport math (zoom/pan → crop rect, clamping) and frame pipeline (crop+scale, RGB→YUYV) with tests. Route: inline. Commit: da64fb1
- T3 [S3, S4.4] Palette parser, egui visuals mapping, live reload on theme switch, with tests. Route: inline. Commit: db3aff4
- T4 [S4.1, S4.3] Capture (V4L2 MJPEG decode) and output device writer. Route: inline. Commit: db3aff4
- T5 [S2, S4.2] GUI: preview, drag pan, scroll zoom, sliders, reset, device status. Route: inline. Commit: db3aff4
- T6 [S1-S4] Verify: tests, clippy, live capture smoke; end-to-end virtual camera after reboot. Route: inline. Commit: f7ffa77 (user confirmed zoom and pan)

## Log

- L1 (user, original request): "I want to create an application that can take hold of my camera/capture device and modify it's output, for example crop, move, add zoom and maybe add some filters later"
- L2 (user): "would you recommend rust for this project or something more performant?" Decision: Rust; heavy filters go to the GPU later (wgpu).
- L3 (user): "this should be a gui application"
- L4 (user): "check ~/omashu_os to see what am I using in my ui and choose the toolkit that adapts better to it". Finding: omashu_os themes every app from `config/themes/<preset>/palette.conf` through per-app adapters; the active preset is the symlink `~/.local/state/omashu_os/theme/current`. Chose egui.
- L5 (evidence): Genius Webcam at /dev/video0 does 1080p/720p at 30 fps only as MJPG; YUYV is 30 fps only up to 640×480. v4l2loopback is configured (video_nr=10, "Omashu Camera", exclusive_caps=1) but needs a reboot to load.
- L6 (user): "yes, implement it"
- L7 (evidence): 23 unit tests green (viewport, pipeline, palette); clippy clean. Hardware: 30 MJPEG frames from /dev/video0 decoded at 1280x720; decode + crop/scale + overview + YUYV averages 11 ms/frame in release (15 ms dev) against a 33 ms budget. GUI launched under Hyprland: live 30 fps preview, IR Black palette applied, virtual camera error shown because /dev/video10 needs a reboot.
- L8 (pending): virtual camera output (hardware test `virtual_camera_accepts_yuyv_frames`) and seeing "Omashu Camera" in another app need the reboot. Drag/scroll/double-click wiring is not yet exercised by a human.
- L9 (user): "could you run all of that for me?" Chose loading v4l2loopback now instead of rebooting (same kernel 6.18.67): `sudo modprobe -d /run/current-system/kernel-modules v4l2loopback devices=1 video_nr=10 card_label="Omashu Camera" exclusive_caps=1`.
- L10 (evidence): /dev/video10 "Omashu Camera" (root:video + user ACL after udev settle). Hardware tests 2/2 pass (camera 10.5 ms/frame release; virtual camera accepts YUYV). With the app running, the device switches to Video Capture and is listed by `v4l2-ctl --list-devices`; ffmpeg reads it at 1280x720, 30 fps (152 frames in 5 s) with correct colors. Pending: a human zooms/pans in the window to confirm the change reaches the virtual camera (no input simulation tool installed).
- L11 (user): "zoom and pan work" — T6 closed.
