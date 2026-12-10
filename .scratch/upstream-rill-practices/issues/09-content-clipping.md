# Choose content clipping and its regression coverage

Type: grilling
Status: resolved

## Question

Should tailrace adopt the content-clipping behaviour from upstream `e8cc9b6`, and if so, what semantics and tests should it carry?

The updated survey found that `e8cc9b6` clips to `(0, 0, content)` and therefore does not cut the left/top edge; tailrace's documented objection to content clipping applies to its output-edge clipping model, not this one. The cut-vs-overlap behaviour change is the thing to confirm.

Do not port the upstream both-edges-cut branch arithmetic: when both horizontal edges cut, it over-extends the clip right by `out_left - win_left`; tailrace's `compute_clip_box` is correct. tailrace also lacks a both-edges-cut regression test. Decide adopt/defer/reject; if adopting, name the test that must accompany the change and whether it belongs in the same later implementation handoff.

Evidence: upstream `e8cc9b6` (`src/layout.zig`, `src/keybinding.zig`, `src/seat.zig`), tailrace `src/layout/common.rs` (`compute_clip_box` / `set_clip_box`), `docs/architecture.md` clip discussion.

## Answer

**Adopt C.1 only; do not port the C.2 arithmetic.** Content clipping is independent of the stacking/vertical decisions.

1. **Semantics.** Send `set_content_clip_box(0, 0, content_w, content_h)`, with `content_w = max(0, current.width - 2·border)` and `content_h = max(0, current.height - 2·border)`; x/y are always 0. Both `layout::common::place_window` and `seat::op_action` send it. Keep the existing `set_clip_box` (border-inset output intersection) as the sole output-edge clip and keep the content-rect show/hide rule. A client that ignores its proposal/bounds is therefore cut at the slot's right/bottom content edge instead of overlapping neighbours; the left/top edge is never cut by content clipping. At the output edge nothing changes: content and the border band are still clipped by `set_clip_box`, and only a window with no content on screen is hidden. Zero width/height keeps the protocol's "clipping disabled" meaning; the explicit `2·border` slot floor from ticket 06 covers it.

2. **Send timing.** Send on every placement/op from the current geometry, including while `capture_sessions > 0`: the proposal is frozen to keep the stream unscaled, but the render-side clip still tracks the slot. Skip fullscreen windows, where the box is ignored and a stale value would be left behind. Deduplicate with a dedicated `sent_content_clip` cache or re-send unconditionally; do not gate on `sent_dimensions`.

3. **Regression coverage.** In the same handoff:
   - Add a `compute_clip_box` unit test for both edges cut on each axis (window wider and taller than the output), asserting the box equals the output intersection. This pins tailrace's `else if + min` form against a future port of upstream's overshoot (`out_left - win_left` horizontally, same algebra vertically).
   - Rewrite `scrolled_window_clips_with_set_clip_box_not_content_clip` in `src/hotplug/windows.rs`: keep the left-edge `set_clip_box` inset assertion, and replace the "zero content-clip requests" assertion with one asserting `(0, 0, content_w, content_h)` with x = y = 0 and the same content size as the proposal.
   - Update the opcode comment in `src/hotplug.rs` and the clip bullets in `docs/architecture.md` to distinguish slot clipping (content clip, origin 0) from output-edge clipping (`set_clip_box`).

4. **Handoff.** A separate later implementation handoff dedicated to content clipping plus these tests and docs/comment updates. Not folded into ticket 06's resolved low-risk corrections set; no dependency on the stacking/vertical decisions.
