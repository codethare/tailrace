# Choose stacking or the flat per-window strip

Type: grilling
Status: resolved

## Question

Should tailrace adopt upstream rill's stack model, keep its flat per-window strip, or take a hybrid?

Upstream `0.8.0` now has `Workspace.stack_list: [Stack]`, a per-stack proportion, and equal cross-axis splits inside a stack. tailrace has one flat `window_list`, per-window `proportion`, preset widths, `ExpandColumnToAvailableWidth`, `CenterColumn`, `is_maximized_to_edges`, and per-window `min_width`/`max_width`.

Decide the product direction and name what tailrace is willing to lose or redesign. If adopting stacks, account for MRU, overview, sticky pulling, window rules, maximize-to-edges, ctl focus, and the hotplug suite. If keeping flat, decide whether any upstream list-surgery ideas are still worth borrowing without the stack model.

Evidence: old survey §2 (`3f70590`, `7f6412a`), upstream `src/types.zig` and `src/layout.zig`, tailrace `src/types.rs` and `src/layout/scroller.rs`. `31eb655` refactors the movement code but does not change the structural verdict.

## Answer

Keep the flat per-window strip. Reject upstream rill's stack model as an upstream port: this is not a permanent ban on a future tailrace-native grouping feature, which would need its own design ticket. Do not borrow stack list-surgery ideas; the flat equivalents are already covered by `layout_anchor`, the adopted unequal-width swap regression test, move-to-workspace insertion, and the existing focus fallback. Keep tailrace's per-window proportion, preset widths, expand/center, maximize-to-edges, `min_width`/`max_width`, and the per-window MRU, overview, sticky, ctl, rules and hotplug semantics unchanged.
