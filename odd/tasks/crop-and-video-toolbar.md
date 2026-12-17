# Crop and on-video toolbar

Adds a free-shape crop (the output stays 1280x720; unused space becomes black bars) and a
floating toolbar over the video so every tool is usable directly on the preview.
Builds on v1 (odd/tasks/v1-virtual-camera.md): viewport.rs, pipeline.rs, engine.rs, app.rs.

## Specs

- S1: "now please implement crop." Chosen meaning: "Free crop, bars fill the rest": "Drag a rectangle of any shape; only that area is shown. The webcam stays 1280×720, so the leftover space is filled with bars (black or blurred)." Decision: black bars in this feature; blurred bars are a later option.
- S2: "I should be able to use any of the tools directly in the video so it's easier to use". Chosen layout: "Floating toolbar (recommended)": "A small toolbar over the video (Move/Zoom, Crop, Reset, fit/fill) that fades out when the mouse leaves. The side panel stays for status and fine sliders."
- S3 (design, derived from S1 + v1): the crop is a rectangle in normalized source coordinates. Zoom and pan work inside the cropped area (pan stays within the crop). The visible area keeps the crop's aspect ratio and is fitted into the output with black bars, centered. With no crop (full frame), output is exactly the v1 output.
- S4 (design, derived from S2): toolbar tools: Move/Zoom (drag pans, scroll zooms at the pointer, double-click resets the view: v1 behavior), Crop (the preview shows the whole camera frame with the crop rectangle, outside darkened; drag inside to move it, drag the 8 handles to resize, drag on empty area to draw a new one; a minimum size prevents empty crops), Reset (clears crop and view). "fit/fill" is dropped: the bars already define fit; noted in Log.
- S5: Existing v1 behavior keeps working: zoom/pan sliders and Reset in the side panel, the source overview (now also outlining the crop), status lines, theme live reload, virtual camera at 1280x720 YUYV 30 fps.

## Tasks

- T1 [S1, S3] Crop model and letterboxed rendering: crop rect type, viewport inside the crop, fit-with-bars pixel pipeline; unit tests first. Route: worker. Commit: 7c92691
- T2 [S2, S4, S5] Floating toolbar and on-video crop editing (handles, move, draw), side panel shows crop; README. Route: worker. Commit: 9d3d2bd
- T3 [S1-S5] Verify: tests, clippy, ffmpeg frame from /dev/video10 with a crop shows bars; user checks the tools on the video. Route: inline. Commit: pending

## Log

- L1 (user): "zoom and pan work, now please implement crop. \n\nAlso, I should be able to use any of the tools directly in the video so it's easier to use"
- L2 (user choice): crop = "Free crop, bars fill the rest"; tools = "Floating toolbar (recommended)".
- L3 (decision): black bars now, blurred later; "fit/fill" toggle dropped because the bars already mean fit. Revisit if the user asks.
- L4 (T1 evidence): RED `nix develop -c cargo test` exited 101 for missing crop APIs; GREEN 27 tests passed; `nix develop -c cargo clippy --all-targets` clean. Committed as 7c92691.
- L5 (T2 evidence): RED `nix develop -c cargo test` exited 101 for missing crop-edit geometry; GREEN 31 tests passed (2 hardware ignored); `nix develop -c cargo clippy --all-targets` clean; release build passed.
- L4 (evidence): 9d3d2bd committed by the parent after 31 tests green and clippy clean. App launched: virtual camera status OK (/dev/video10 1280x720), ffmpeg reads a frame. The toolbar could not be confirmed by screenshot (hover from `hyprctl dispatch movecursor` did not show it); pending the user check.
