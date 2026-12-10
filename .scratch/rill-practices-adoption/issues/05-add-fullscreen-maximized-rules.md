# 05: Add fullscreen and maximized window rules

**What to build:** A window rule can open a window fullscreen or maximized. Background fullscreen becomes a state immediately but compositor ownership waits until the window is globally focused; maximized means tiled full column width, not maximize-to-edges.

**Blocked by:** 02 — Harden width bounds and configuration parity

**Status:** resolved

- [x] `open_fullscreen` is an any-match rule field; `open_maximized` is an any-match rule field for tiled windows.
- [x] A background window with `open_fullscreen` reports fullscreen and receives no compositor fullscreen handoff until it becomes globally focused.
- [x] Focusing a background fullscreen window on another output, with no geometry change, sends exactly one handoff; repeated manage is idempotent.
- [x] A manual fullscreen toggle overrides the rule state; reload does not reapply rules to already-mapped windows.
- [x] `open_maximized` sets the tiled column proportion to 1.0 and is ignored for floating and scratchpad windows; it is not mapped to maximize-to-edges.
- [x] Floating windows honor fullscreen; scratchpad windows ignore it.
- [x] The glossary separates the WM fullscreen state from the focused-only compositor handoff.
