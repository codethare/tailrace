# Update the upstream rill delta to 2c973a6

Type: research
Status: resolved

## Question

What changed in upstream rill between `2b92ccb` and `2c973a6`, and which of those changes alter the set of practices tailrace should consider?

The old survey is `docs/research/upstream-rill-delta.md`; it stops at `2b92ccb`. Upstream now has `0.8.0` released and `12` further commits on `main`, including `river-workspace-v1`, `layout_override`, content clipping and the stack-movement refactor.

Read the upstream tree and commits, not secondary summaries. For each new commit, determine:

- what behaviour or architecture it changes;
- whether tailrace has an equivalent, a gap, or no applicable analogue;
- which tailrace files/tests would be in scope if adopted;
- whether it is Zig-specific and should be excluded.

Append a new section to `docs/research/upstream-rill-delta.md` rather than rewriting the old evidence. Cite upstream commit paths/lines and tailrace paths. Classify each finding as `adopt candidate`, `product decision`, `already equivalent`, `not applicable`, or `open question`; do not make the adoption decision for a product decision.

Do not change production code. Keep the old survey's source table intact and add the new commits and URLs.

## Answer

The survey is extended by +195 lines on branch [`research/upstream-rill-2c973a6`](https://github.com/codthare/tailrace/tree/research/upstream-rill-2c973a6), commit [`e8fbb22`](https://github.com/codthare/tailrace/commit/e8fbb2201850bc067d0f93871d095bc0b286a9d3); old evidence is byte-identical. No PR, no merge.

- `2b92ccb` is an ancestor of `0.8.0`; `31eb655`..`d45feef` are in the release, while `a159286`..`2c973a6` are `0.8.1-dev`.
- `river-workspace-v1` is a real adopt candidate for tailrace's fixed slots, with two hazards: group creation currently happens outside the manage sequence upstream, and output hotplug identity is unresolved.
- `layout_override` is a small adopt candidate; tailrace's binding rebuild is already inside the manage cycle, and the index is not client-validatable.
- Content clipping is a genuine adopt candidate with different semantics from tailrace's output-edge `set_clip_box`; the upstream both-edges-cut branch arithmetic is a regression and tailrace's `compute_clip_box` is correct.
- Old §7 is stale: live proportion clamping already landed upstream; tailrace is already equivalent except for negative `min_width` and the pointer/keyboard resize minimum mismatch.
- `31eb655` does not change the stacking decision; `a929b3f` is equivalent; `04885cb`/`4afbf96` are Zig/Rust-inapplicable.
- Tailrace's protocol pin predates river main's WM protocol v7; refresh it before any workspace protocol work.

