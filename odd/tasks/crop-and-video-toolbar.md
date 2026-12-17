# Crop and on-video toolbar

Adds a free-shape crop (the output stays 1280x720; unused space becomes black bars) and a
floating toolbar over the video so every tool is usable directly on the preview.
Builds on v1 (odd/tasks/v1-virtual-camera.md): viewport.rs, pipeline.rs, engine.rs, app.rs.

## Specs

- S1: "now please implement crop." Chosen meaning: "Free crop, bars fill the rest": "Drag a rectangle of any shape; only that area is shown. The webcam stays 1280×720, so the leftover space is filled with bars (black or blurred)." Decision: black bars in this feature; blurred bars are a later option.
- S2: "I should be able to use any of the tools directly in the video so it's easier to use". Chosen layout: "Floating toolbar (recommended)": "A small toolbar over the video (Move/Zoom, Crop, Reset, fit/fill) that fades out when the mouse leaves. The side panel stays for status and fine sliders."
- S3 (revised by L5-L6): ONE output rectangle ("region") in normalized source coordinates is the only state: zoom, pan and crop all edit it. User words: "I should see the video in the main screen. The entire video should always be "visible". The part that stays out of the output should be covered by a semi-transparent cover." Scroll scales the region around the pointer keeping its aspect ("if I scroll it should zoom"); drag inside moves it; "I should be able to move the borders of the visible section to change the crop by hand" (4 edges + 4 corners, any aspect, minimum size, always inside the frame); double-click resets to the full frame. The output is the region fitted into 1280x720 with centered true-black bars when its aspect is not 16:9. Full-frame region == exact v1 output.
- S4 (revised by L5-L6): "we can have 2 modes, ones that only shows the output and the other than does what I just said." Editor mode (default): the main area shows the whole camera frame at full resolution, a semi-transparent dark cover outside the region, the region border in the palette accent and 8 handles with resize cursors. Output mode: the main area shows exactly what the virtual camera receives (bars included); scroll zooms at the pointer and drag pans there too. The floating toolbar over the video (fades when the pointer leaves) has the Editor/Output toggle and Reset.
- S5 (revised): the side panel keeps Reset, status lines, theme reload, and a zoom slider (scales the region about its center, keeping aspect) and pan sliders (move its center); the source overview outlines the region. Virtual camera stays 1280x720 YUYV 30 fps.

- S6: "something else to add is to flip the image in the output port (but not the actual output) so I can see myself mirrored or not". Decision: a Mirror toggle in the floating toolbar flips only the in-app preview horizontally, in both Editor and Output modes; the virtual camera output is never mirrored. Pointer interactions (scroll anchor, drag move, handle resize, hit-testing, cursor icons) follow what is shown on screen. Default: off.

## Tasks

- T1 [S1, S3] Crop model and letterboxed rendering: crop rect type, viewport inside the crop, fit-with-bars pixel pipeline; unit tests first. Route: worker. Commit: 7c92691
- T2 [S2, S4, S5] Floating toolbar and on-video crop editing (handles, move, draw), side panel shows crop; README. Route: worker. Commit: 9d3d2bd
- T3 [S1-S5] Verify: tests, clippy, ffmpeg frame from /dev/video10 with a crop shows bars; user checks the tools on the video. Route: inline. Commit: pending
- T5 [S6] Mirror toggle for the preview only; geometry tests first. Route: worker. Commit: becdb8f
- T4 [S3, S4, S5] Rework to one output region with Editor/Output modes (replaces the crop+viewport layering and the Crop tool mode); tests first. Route: worker. Commit: 35f1cac

## Log

- L1 (user): "zoom and pan work, now please implement crop. \n\nAlso, I should be able to use any of the tools directly in the video so it's easier to use"
- L2 (user choice): crop = "Free crop, bars fill the rest"; tools = "Floating toolbar (recommended)".
- L3 (decision): black bars now, blurred later; "fit/fill" toggle dropped because the bars already mean fit. Revisit if the user asks.
- L4 (T1 evidence): RED `nix develop -c cargo test` exited 101 for missing crop APIs; GREEN 27 tests passed; `nix develop -c cargo clippy --all-targets` clean. Committed as 7c92691.
- L5 (T2 evidence): RED `nix develop -c cargo test` exited 101 for missing crop-edit geometry; GREEN 31 tests passed (2 hardware ignored); `nix develop -c cargo clippy --all-targets` clean; release build passed.
- L4 (evidence): 9d3d2bd committed by the parent after 31 tests green and clippy clean. App launched: virtual camera status OK (/dev/video10 1280x720), ffmpeg reads a frame. The toolbar could not be confirmed by screenshot (hover from `hyprctl dispatch movecursor` did not show it); pending the user check.
- L5 (user): "I don't like it. I should see the video in the main screen. The entire video should always be "visible". The part that stays out of the output should be covered by a semi-transparent cover. In fact, we can have 2 modes, ones that only shows the output and the other than does what I just said. \n\nThen if I scroll it should zoom (that works), I should be able to move the borders of the visible section to change the crop by hand."
- L6 (user confirmed): one output rectangle on the full frame: scroll zooms it, drag inside moves it, drag edges/corners reshapes it (bars if not 16:9); Editor and Output view modes. S3-S5 rewritten; T4 opened; T3 now verifies T4.
- T4 evidence: RED `nix develop -c cargo test` exited 101 because `Region`/`ResizeHandle` did not exist; GREEN 23 unit tests passed (2 hardware tests ignored). Replaced the obsolete two-layer viewport tests and Crop-mode hardware setup with one-region rule tests; full-frame `crop_fit_rgb` v1-equivalence test remains. `nix develop -c cargo clippy --all-targets` clean and `nix develop -c cargo build --release` passed. Commit: 35f1cac.
- L7 (evidence): 35f1cac committed by the parent: 23 unit tests + 2 hardware tests green, clippy clean. App launched on workspace 6 (Lua Hyprland: `hyprctl dispatch 'hl.dsp.window.move({ workspace = "6", follow = false, window = "class:omashu-camera" })'`); ffmpeg reads /dev/video10. Visual check pending the user (workspace 6 not on screen).
- L8 (user): "I love it. something else to add is to flip the image in the output port (but not the actual output) so I can see myself mirrored or not"
- T5 evidence: RED `nix develop -c cargo test` exited 101 because mirrored screen/source mapping APIs did not exist; GREEN 26 unit tests passed (2 hardware tests ignored). `nix develop -c cargo clippy --all-targets` clean; `nix develop -c cargo build --release` passed. Commit: becdb8f.
- L9 (evidence): becdb8f committed by the parent: 26 unit tests green, clippy clean; pipeline.rs and engine.rs untouched (the virtual camera cannot be mirrored). Relaunched on workspace 6; ffmpeg reads /dev/video10. Visual check pending the user.
- L10 (user): "it's working.\n\nsomething that's not great yet is that when I try to move the crop lines I have to be very on point to be in the marker"
- L11 (fix, inline): hit_handle now grabs the whole length of each edge and corners first, with a 12 px per-axis margin (was: only the 8 markers, about 10 px). RED 8 failing, GREEN 32 tests, clippy clean.
- L12 (user): "better now" — edge grabbing fix accepted.
