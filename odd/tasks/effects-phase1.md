# Effects phase 1: GPU effects pipeline and global effects

First effects phase: a wgpu (GPU-only) effects stage with an Effects on/off switch, plus global
effects (blur, black and white, pixelate, tint) applied to the whole output image.
Phases 2 (person segmentation + background blur) and 3 (per-layer effects, background
replacement) come later and build on this pipeline.

## Specs

- S1: "I'd like to have a couple of effects where we can separate the person from the background and then some general effects (maybe apply effects to the foreground, to the background or to everything)". Phase 1 covers only the general effects applied to everything; segmentation and per-layer targets are later phases.
- S2: "have a switch that chooses cpu vs gpu and when cpu is enabled we disable effects". Agreed UI: an "Effects: on/off" switch. Off = exactly today's CPU pipeline (crop/zoom/pan/mirror), no GPU work. On = effects run on the GPU through wgpu (WGSL shaders), implemented once; there is no CPU implementation of effects.
- S3 (agreed): GPU detection is automatic. If no usable wgpu adapter/device exists or it fails, the switch is disabled and shows the reason (e.g. "Effects need a GPU: no compatible adapter found"); the app keeps working without effects and never crashes. A GPU failure while running turns effects off with the reason shown.
- S4 (agreed): the switch can be flipped live; the virtual camera keeps the same format (1280x720 YUYV 30 fps).
- S5 (agreed): phase 1 effects, each with its own enable and controls: blur (radius), black and white (amount), pixelate (block size), tint (color + strength). They apply in a fixed order: pixelate, blur, black and white, tint. Disabled effects cost nothing.
- S6 (revised by L13): effects apply to the output frame (after crop/zoom, before YUYV conversion), and Editor mode must show them too: "in the editor view the effect is not applied. I should be applied to the section on the output." Inside the output region, Editor draws the effected output frame's content (bars excluded) so it matches the virtual camera exactly; outside the region stays the raw frame under the cover. Respect Mirror. The "Effects are shown in Output mode" hint goes away.
- S7 (agreed): tests for effect parameters and on/off switching; measure the per-frame time with effects on.
- S8 (L13): "in output mode, panning with the mouse sould be inverted, meaning, if I grab the image and move the mouse, te point I pinched on should move with the mouse (which is effectively inverted from the editor view)". The source point under the pointer at drag start stays under the pointer while dragging (until the region hits the frame edge), with and without Mirror.

## Tasks

- T1 [S2, S3, S5, S7] GPU effects module: wgpu device setup with error-reporting detection, WGSL shaders for the four effects, effect settings model with clamping and fixed order; unit tests for settings, and GPU tests (#[ignore], run locally) for each effect's output on small images. Route: worker. Commit: b5325c2
- T2 [S2-S6] Wire into engine and UI: Effects switch with disabled reason, per-effect controls in the side panel, live toggling, GPU failure fallback, Editor hint; README. Route: worker. Commit: 7f32d89
- T4 [S6, S8] Effects drawn inside the region in Editor mode; grab-style panning in Output mode; pure tested mapping functions. Route: worker. Commit: 7aa12eb
- T3 [S1-S7] Verify: tests, clippy, CI-safe (GPU tests ignored), local GPU tests, per-frame timing with effects on the RTX 5070, ffmpeg frame from /dev/video10 with an effect, user check. Route: inline. Commit: pending

## Log

- L1 (user): "what do you think about adding some effects to the app, would it be worth it? I'd like to have a couple of effects where we can separate the person from the background and then some general effects (maybe apply effects to the foreground, to the background or to everything)"
- L2 (user): "should we add gpu acceleration? maybe the user could choose ?"
- L3 (user): "maybe what we can do is have a switch that chooses cpu vs gpu and when cpu is enabled we disable effects"
- L4 (user): "I like it, go ahead" (to: phase 1 = wgpu effects pipeline, Effects on/off switch with GPU detection, global blur/B&W/pixelate/tint, tests and timing).
- L5 (evidence): GPU is an NVIDIA RTX 5070. eframe 0.38 already depends on wgpu (use `eframe::wgpu` to avoid a second wgpu version). The current CPU pipeline costs about 11 ms/frame of a 33 ms budget. CI runners and the Nix build sandbox have no GPU.
- L6 (T1 evidence): Added GPU-only `effects` module using `eframe::wgpu`, reusable per-size ping-pong resources, settings/pass-order unit tests, and ignored RTX GPU-output/timing tests. `nix develop -c cargo test` passed (35 passed, 7 GPU ignored); `nix develop -c cargo test -- --ignored gpu` passed (7 passed) on NVIDIA GeForce RTX 5070; all four effects averaged 9.39 ms/frame at 1280x720. `nix develop -c cargo clippy --all-targets` and `nix develop -c cargo build --release` passed. Added `bytemuck` for POD GPU uniforms and `pollster` for headless async wgpu setup. Commit: pending.
- L7 (parent verification): 35 tests + 7 GPU tests green on the RTX 5070, clippy clean; release timing 4.74 ms/frame for all four effects at 1280x720 (9.39 ms in a debug build).
- L8 (T2 evidence): Wired effects into the capture thread after crop/fit and before YUYV conversion, with shared live settings, automatic GPU availability/error status, runtime fallback to unprocessed frames, Output-mode preview effects, Editor-mode hint, and side-panel controls. Added pure engine tests for skip and runtime-failure transitions. `nix develop -c cargo test` passed (37 passed, 7 GPU ignored); `nix develop -c cargo test --release -- --ignored gpu` passed (7 passed); clippy and release build passed. Commit: pending.
- L9 (parent verification): 7f32d89: 37 tests + 7 GPU tests green, clippy clean. App relaunched on workspace 6 with effects off by default; /dev/video10 at 30 fps (152 frames in 5 s). ffmpeg reports a few "non monotonically increasing dts" warnings from v4l2loopback timestamps (6 in 5 s), with no frame loss. Not yet checked: an effect visible on /dev/video10 (needs the GUI switch), pending the user.
- L10 (user): "I installed omashu-camera from nix and it doesn't look as good as before, the side bar is cut off" (screenshot of the effects dev build at about 1283x650: video drawn over the panel, slider labels cut on the right, overview cut at the bottom).
- L11 (fix, inline): effects sliders used `.text()` labels beside the slider and overflowed the 260 px panel. Labels now sit above the sliders, the panel scrolls, the preview is sized and clipped to the central panel, and the window has a 900x520 minimum. 37 tests green, clippy clean.
- L12 (parent verification): relaunched e63c0ba on workspace 6 at 1280x640; screenshot shows the full side panel (no overlap, labels fit, Effects section with the RTX 5070, and the Source overview reachable by scrolling); the preview stays inside the central area.
- L13 (user): "I see what's happening, in the editor view the effect is not applied. I should be applied to the section on the output.\n\nAlso, in output mode, panning with the mouse sould be inverted, meaning, if I grab the image and move the mouse, te point I pinched on should move with the mouse (which is effectively inverted from the editor view)"
- L14 (T4 evidence): Editor frames with an active non-noop effect now carry the already-effected virtual-camera output alongside the raw source; the UI maps its crop-fit content UVs (excluding bars) onto the output region and mirrors its UVs when requested. Output drag now grab-pans from its drag-start region, with pure tests for normal/mirrored grab, edge clamping, and non-16:9 content UVs. `nix develop -c cargo test` passed (41 passed, 7 GPU ignored); `nix develop -c cargo test --release -- --ignored gpu` passed (7 passed); clippy clean; release build passed. Commit: pending.
- L15 (parent verification): 7aa12eb: 41 tests + 7 GPU tests green, clippy clean; relaunched on workspace 6. Visual check of the Editor effect overlay and Output grab panning pending the user.
- L16 (user): "excellent!" confirms the Editor effects overlay and Output grab panning (T4). Still unchecked: an effect frame read from /dev/video10 (the app was closed).
