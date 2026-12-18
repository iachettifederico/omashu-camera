# UI polish: bigger, prettier controls

Make the side panel and the on-video toolbar larger and more polished, keeping every existing
control and behavior.

## Specs

- S1: "now I'd like you to make the controls better, I see it too small, make them a bit bigger and prettier".
- S2 (design, derived from S1): larger type and hit targets: body text about 15-16 pt, section headings about 18-20 pt, small/status text about 13 pt; buttons, sliders and toggles about 28-32 px tall with comfortable padding; the side panel widens from 260 px to about 320 px. Context: the main monitor is 3840x2160 at scale 1, which is why the current egui defaults look tiny.
- S3 (design): the side panel is organized in rounded cards (palette `surface` fill, ~10 px corner radius, ~12 px inner margin, spacing between cards): View (zoom, pan, Reset), Effects (master switch with GPU line, then one sub-block per effect with its toggle and controls), Source (overview), Status (camera, virtual camera, fps, theme). Section titles use the heading size. On/off controls (Effects master switch, per-effect enables, Mirror) are drawn as toggle switches (pill shape, accent when on) instead of checkboxes. Slider value boxes have a fixed width so rows line up.
- S4 (design): the floating video toolbar gets larger buttons with more padding and rounded corners; Editor/Output is a two-segment control showing the active mode in the accent color; Mirror shows its on state in the accent color; Reset stays a plain button. It still fades when the pointer leaves the video.
- S5: everything follows the omashu_os palette (bg, fg, surface, accent, border, urgent) and keeps reloading on theme switch; nothing overflows the panel (no slider `.text()` labels beside sliders; the panel scrolls when short); the preview never draws over the panel; all existing behavior and tests stay unchanged.

- S6: "when I click on one of the sliders I should be able to move it point by point with the left and right arrows." Clicking (or dragging) a slider gives it keyboard focus; Left/Right arrows change it by one step: blur radius 1 px, pixelate block 1, tint strength 0.01, zoom 0.01, pan 0.005. Arrow keys must not also move anything else while a slider has focus.
- S7: "B&W is an on and off". Black and white has no amount slider; enabled means full black and white (amount fixed at 1).
- S8: "The reset button should just reset the view modifications and effects should have it's own reset". View Reset (side panel and video toolbar) restores only the region (zoom, pan, crop); it does not touch effects or Mirror. The Effects card gets a "Reset effects" button that restores every effect to its default parameters and turns each effect off, leaving the Effects master switch as it is.

## Tasks

- T1 [S1-S5] Style scale + card layout + toggle switch widget + toolbar polish; pure helpers tested. Route: worker. Commit: 2b9cfa7
- T3 [S6-S8] Slider keyboard stepping, B&W on/off, separate view and effects resets; tests first. Route: worker. Commit: 09c4c03
- T2 [S1-S5] Verify: tests, clippy, screenshots of Editor and Output on workspace 6, user check. Route: inline. Commit: pending

## Log

- L1 (user): "excellent!\n\nnow I'd like you to make the controls better, I see it too small, make them a bit bigger and prettier"
- L2 (evidence): main monitor DP-1 is 3840x2160 at scale 1 (hyprctl monitors). The current panel is 260 px with egui default sizes. "excellent!" also confirms the effects-phase1 T4 behaviors (Editor effects overlay, Output grab panning).
- L3 (evidence, T1): Added palette-backed scaled style (15.5 body/button, 20 heading, 13 small, 14 monospace; 32 px controls), 320 px card-based controls, palette toggle widget, and larger fading toolbar. `nix develop -c cargo test` passed (44 passed, 9 ignored); Commit pending.
- L4 (parent verification): 2b9cfa7: 44 tests green, clippy clean; app relaunched on workspace 6. Screenshot not possible (workspace 6 was not on screen); visual check pending the user.
- L5 (user): "better. One more thing, when I click on one of the sliders I should be able to move it point by point with the left and right arrows. \nB&W is an on and off\nThe reset button should just reset the view modifications and effects should have it's own reset"
- L6 (decision): Mirror stays untouched by View Reset (a viewing preference, not an output modification); Reset effects leaves the master switch alone. Revisit if the user objects.
- L7 (evidence, T3): Added focused slider arrow-key stepping with accent focus rings; changed B&W to an on/off full-strength effect; split View Reset from Reset effects (which preserves the master switch). Rewrote B&W settings and GPU tests for the toggle rule. `nix develop -c cargo test` passed (48 passed, 7 ignored; 2 hardware ignored); release GPU tests passed (7); clippy clean; release build passed. Commit pending.
- L8 (parent verification): 09c4c03: 48 tests + 7 GPU tests green, clippy clean; relaunched on workspace 6; manual check pending the user.
