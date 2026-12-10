# Upstream rill practices worth adopting

## Destination

A decision-ready adoption shortlist for tailrace: for each candidate upstream rill practice, record `adopt`, `defer`, or `reject`, with the reason, risk and rough size. No implementation in this effort; implementation is a later effort.

## Notes

- Tracker: local Markdown, `.scratch/upstream-rill-practices/`.
- Upstream source: `/home/oho/as/wayland/rill` at `2c973a6` (2026-12-07, `0.8.1-dev`; `0.8.0` released).
- tailrace baseline at effort start: `3ecb109`; flat per-window strip, fixed `[Workspace; 10]`, no animations. The accepted workspace model is now dynamic per-output `Vec<Workspace>`.
- Prior evidence: `docs/research/upstream-rill-delta.md` at upstream `2b92ccb`; this effort keeps that document and appends the new delta instead of rewriting it.
- Final artifact: Phase 2 publishes the adoption spec under `.scratch/rill-practices-adoption/`; it does not overwrite this map or its decision tickets.
- Accepted constraints from charting:
  - Destination is a decision record, not code (Q1 A).
  - Scope covers user-visible behaviour, architecture and protocol; excludes Zig-only toolchain, memory and style work (Q2 A).
  - Baseline is upstream HEAD `2c973a6`, including `0.8.1-dev` beyond `0.8.0` (Q3 A).
  - Order by product fit to tailrace's flat per-window model, maintenance/test cost, and protocol risk; never port for parity alone (Q4 A).
  - Keep the old survey as historical evidence (Q5 A).
- Skills: use `grilling` and `domain-modeling` for decision tickets; use `research` for research tickets.
- Ticket type is recorded by the `Type:` line; local Markdown has no native issue labels.

## Decisions so far

- [Update the upstream rill delta to 2c973a6](issues/01-upstream-delta-2c973a6.md): extended the survey; `river-workspace-v1`, `layout_override` and content clipping are adopt candidates; stacking verdict stands; tailrace's `layout_anchor` already covers the upstream scroll-cursor finding.
- [Decide the low-risk upstream corrections to adopt](issues/06-low-risk-corrections.md): adopt unequal-width swap regression, `open_fullscreen`, `open_maximized` as tiled `proportion = 1.0`, negative-bounds rejection plus explicit `2·border` floor, pointer/touch resize floor, full default-config equality, and generated bind versions; do not re-port the scroll cursor.
- [Choose content clipping and its regression coverage](issues/09-content-clipping.md): adopt slot content clipping at `(0,0,content_w,content_h)` in placement and ops; keep output-edge clipping on `set_clip_box`; skip fullscreen; cover both-edges and rewrite the old prohibition test; separate handoff.
- [Decide whether to add XKB layout overrides](issues/07-xkb-layout-overrides.md): adopt global `keybindings_layout_override` plus per-binding `inherit`/`disabled`/`{ index }`, one config for all seats, no client-side range validation, reuse `setup_keybindings` lifecycle.
- [Choose the workspace identity model](issues/04-workspace-model.md): replace fixed slots with dynamic per-output `Vec<Workspace>` and opaque `WorkspaceId`; names are optional stable labels, numeric references clamp to the tail, eager named creation with a no-output pool, one trailing empty, reload unnames removed declarations, primary/home rules, and projection boundary for 05.
- [Decide whether to expose workspaces through river-workspace-v1](issues/05-river-workspace-exposure.md): optional adoption with graceful no-global fallback; per-output groups, assign-before-destroy hotplug, activate|assign capabilities, full export with `[0,position]`, manage-only `layout::apply` timing, pin refresh to `dba7e0e`/WM v7, and four mini-server tests.
- [Choose stacking or the flat per-window strip](issues/02-stacking-or-flat.md): retain the flat per-window strip; reject the upstream stack model as a port, keep per-window width/overview/MRU/sticky/ctl/rules semantics, and treat future tailrace-native grouping as a new design effort.
- [Choose vertical scrolling and the axis seam](issues/03-vertical-axis.md): defer vertical scrolling behind a real portrait/rotated-output need; if resumed, do complete axis-neutral only; do not introduce AxisRect/Direction now or an output-only half-step.
- [Decide whether to add per-seat passthrough](issues/08-passthrough.md): defer behind a concrete client-input or games/VM/remote-desktop need; if built, per-seat, action-only, fail-open rebuild, bindings-only interception, overview mutual exclusion, info log, no ADR.
- [Choose open_fullscreen behavior for non-focused workspaces](issues/10-open-fullscreen-scope.md): set the fullscreen state at map time, hand the compositor ownership only when the window is globally focused; one boolean, no reload replay, per-pass latch, cross-output regression, floating honored, scratchpad ignored.

## Not yet specified

<!-- empty: every evidenced decision is either resolved above or ruled out below -->

## Out of scope

- Implementing any adopted practice; that belongs to a later effort.
- Zig-specific build, allocation/deinit and local-naming refactors (`04885cb`, `4afbf96`, `c4a098e`, and toolchain commits).
- Porting upstream's animation system; tailrace deliberately has no animations.
- Upstream parity as a goal by itself.
- Axis-neutral keybinding action families (`Direction`, `focus`, `move_stack`, `send_stack`); vertical scrolling is deferred, so this rewrite is not on the route.
