# Decide the low-risk upstream corrections to adopt

Type: grilling
Status: resolved

## Question

Which low-risk upstream corrections should tailrace adopt, and which should it reject or defer?

Consider as one decision set:

- `7b3ce20` + `15b7439`: a per-workspace scrolling cursor so a window swap is visible. The updated survey says tailrace already has `Workspace.layout_anchor` set in the move arms and taken on every layout pass, while upstream still leaves a stale cursor on its no-focus path. Verify the existing tests and mark `already done` if they cover the unequal-width move; do not re-port.
- `4093b2f`: tiled proportion validation/clamping. The updated survey says old §7 is stale: upstream's live `Stack.proportion` is now clamped and tailrace validates at parse time plus action/consumer paths. Check the remaining gaps rather than scheduling the old verdict. Known gaps: negative `min_width` is accepted, and pointer resize clamps to `0` while keyboard resize uses `2·border` (`src/seat.rs:224-227` vs `src/keybinding/dispatch.rs:196-206`).
- rule actions `open_fullscreen` and `open_maximized`: tailrace has neither; `open_maximized` should map to `proportion = 1.0`, not maximized-to-edges.
- `c5ad051`: default-config drift test; tailrace's example config test is weaker than value equality.
- `c4a098e` (optional): derive the duplicated protocol bind-version literals in `src/app.rs` from generated interfaces; small, architecture-only.

For each item, record adopt/defer/reject and the reason, naming the current tailrace files and tests. Do not implement here; hand off the adopted set as a later spec/implementation candidate. If an item was already fixed since the old survey, mark it `already done` rather than scheduling it.

## Answer

All seven decisions accepted; this ticket records the adopted set only. Nothing is implemented here.

1. Swap scroll cursor (`7b3ce20`, `15b7439`) — **already done** (implementation), **adopt** one XS regression test. `layout_anchor` is set in both move arms before the swap (`src/keybinding/dispatch.rs:361-388`) and taken/cleared on every pass (`src/layout/mod.rs:28-33,43,58,114`); the existing tests (`src/hotplug/keybindings.rs:255,288,326`) are equal-width only. Follow-up: add an unequal-width left/right move test pinning the right-edge alignment; fix the anchor formula only if it fails. Do not re-port the cursor.
2. `open_fullscreen` — **adopt**. Add `WindowRule::open_fullscreen: bool` (any-match like `floating`/`scratchpad`, `src/types.rs:354-375`), set `WindowGeom.is_fullscreen` at map time through `src/rules.rs` and `src/window.rs:392-470`; the focused fullscreen handoff (`src/layout/mod.rs:406-420`) is unchanged. The later spec must define the non-focused-workspace case, or scope the rule to the focused workspace. No `7fbdedb` initial-rect port: `start_rect` never reaches the compositor.
3. `open_maximized` — **adopt** as `WindowRule::open_maximized: bool`, mapped to `proportion = 1.0` for tiled windows only and ignored for floating/scratchpad. Keep the upstream field name; do not map to `is_maximized_to_edges`. Accepted consequence: `ToggleMaximizeColumn` on such a window goes to 0.5 because no separate maximized flag stores the previous width; revisit if stacking lands.
4. Tiled proportion/width bounds — **adopt** the hardening. Reject negative `min_width`/`max_width` at parse time (`src/config.rs:79-85`; 0 remains "no bound") and make the `2·border` floor explicit in `width_with_gap` (`src/layout/scroller.rs:245-267`) so a negative client hint cannot defeat it. Tests: a negative rule bound is a parse error; a sub-`2·border` slot is floored. Cross-rule merged `min > max` remains unvalidated: per-field first-match makes it runtime-dependent, and min wins by design.
5. Pointer/touch resize minimum — **adopt** unifying to `2·border`. Change `src/seat.rs:224-227` to clamp to `2 * border` instead of 0, matching keyboard floating resize (`src/keybinding/dispatch.rs:195-201`, `src/layout/common.rs:78-110`); add a pointer-resize floor test. A floating window can no longer be dragged to zero size.
6. Default-config drift test — **adopt** full value equality: assert `parse(include_str!("../config.example.toml")) == default_config()` in `example_config_parses` (`src/config.rs:394-401`). Future non-default example values must stay commented.
7. Generated bind versions (`c4a098e`) — **adopt** (XS). Re-export the three generated interface statics from `src/river.rs` as `pub(crate)` and derive the versions in `src/app.rs:161,169,177` from `.version` instead of 6/3/1. A `const` cannot read a `static`; use a runtime expression or local. The XML becomes the single source; bumping it auto-raises the bind and must be reviewed for unimplemented events/requests. `src/hotplug.rs:60-140` opcode tables remain out of scope.

Handed off as a later spec/implementation candidate: the unequal-width swap regression test; the `open_fullscreen`/`open_maximized` rule fields with the mapping and scope above; negative-bounds parse rejection plus the explicit `2·border` floor; the pointer/touch `2·border` clamp; the full default-config equality test; the generated bind versions.
