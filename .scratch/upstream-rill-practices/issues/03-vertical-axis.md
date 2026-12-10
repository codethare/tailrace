# Choose vertical scrolling and the axis seam

Type: grilling
Status: resolved

## Question

Should tailrace support vertical scrolling, and if so, should it adopt upstream's `AxisRect` / `Direction` seam or a narrower output-direction switch?

Upstream `0.8.0` supports horizontal or vertical scrolling per output and collapses direction-specific actions into direction-carrying actions. tailrace's scroller, indicator, gaps, preset widths and width bounds are all horizontally named and implemented.

Decide the product scope first: no vertical mode, vertical as an output option, or full axis-neutral layout. Then decide whether the `AxisRect`/`Direction` abstraction is justified by the chosen scope. Name the cost of preserving `ContentBounds` width bounds when the scroll axis becomes height, and the cost of maintaining two test matrices.

Evidence: old survey §1 (`6a4cbfc`), upstream `src/types.zig`, `src/layout.zig`, `src/movement.zig`, tailrace `src/layout/scroller.rs`, `src/indicator.rs`, `src/keybinding/dispatch.rs`.

## Answer

- **Verdict: defer.** Tailrace stays horizontal-only for now; vertical scrolling is not added. (Q1 = B.)
- **Trigger:** a real user need for a portrait/rotated output, or tailrace gaining per-output layout configuration for another reason. It is not a backlog item.
- **If built:** only the complete axis-neutral shape — per-output direction, axis-neutral layout, and direction-carrying actions, with both axes tested. **Output-only direction is rejected** as a shipping form: it inverts the arrow keys, still needs the workspace-offset and initial-placement axis work, and forces a later rewrite.
- **Axis seam now:** reject adopting `AxisRect`/`Direction` independently of the feature (Q2 = A). With one axis, explicit x/y is clearer; a future effort adds at most a private main/cross helper inside `layout`, not an upstream-style global `AxisRect` or cached `axis_rect`.
- **Boundaries for a future effort** (Q3–Q8 are not decided now, only bounded):
  - **Actions:** collapse the 28 axis-related variants into direction-carrying actions; floating moves stay physical; existing configs break with a documented migration.
  - **Bounds:** the scroll axis uses `min_height`/`max_height`; the cross axis uses `min_width`/`max_width`, centering bands narrower than the output; window rules gain matching height fields.
  - **Indicator:** keep the horizontal card as a main-axis progress bar; do not build a vertical rail or disable it.
  - **Naming:** axis-neutral rename of the width-named config and actions (`preset_sizes`, `default_proportion`, …); keep the physical gap names; redefine `Column`, `Proportion` and `Fixed preset` as scroll-axis terms.
  - **Tests:** parameterize the pure geometry tests over both axes plus targeted integration cases; do not duplicate whole suites.
- No code, map or other ticket changes.
