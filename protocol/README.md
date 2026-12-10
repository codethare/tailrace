<!--
SPDX-FileCopyrightText: © 2026 Julian Andrews
SPDX-License-Identifier: AGPL-3.0-or-later
-->

# Vendored river protocols

These XML files are vendored unmodified from the river compositor
(<https://codeberg.org/river/river>, MIT, © Isaac Freund). They are consumed at
build time by `wayland-scanner` (see `src/river.rs`), so changing them changes
the generated client API and can require handler updates in `src/`.

The vendored state matches river `main` commit
[`dba7e0e`](https://codeberg.org/river/river/commit/dba7e0ef05adc84195fb0e7a5ba1b8af876ed447)
(2026-12-07, "build: install river-workspace-v1.xml"):

| File | Interface versions | Upstream drift |
|---|---|---|
| `river-window-management-v1.xml` | v7 | none |
| `river-xkb-bindings-v1.xml` | v3 | none |
| `river-layer-shell-v1.xml` | v1 | none |
| `river-workspace-v1.xml` | v1 | none |

`wlr-layer-shell-unstable-v1.xml` is vendored separately from wlroots
(<https://gitlab.freedesktop.org/wlroots/wlroots>, MIT, © Drew DeVault) because
tailrace draws the overflow card itself. Only v1 requests are used.

Since the previous pin (`fd5ea7f`, v6), the window management protocol gained
v7: `river_seat_v1.notify_next_keyboard_input` and the matching
`keyboard_input` event (both unused for now), and the new
`river-workspace-v1.xml` exposes workspace state to `ext-workspace-v1` clients.
The xkb bindings and layer shell protocols still match the v0.4.8 release
byte-for-byte. Because v7 is newer than the v0.4.8 release, tailrace requires
River `main` at `dba7e0e` or later advertising `river_window_manager_v1` v7;
`river-workspace-v1` is optional: tailrace projects its dynamic workspaces when
the global is advertised and behaves unchanged without it. Bind versions are
taken from the generated interfaces, never written by hand.

Newer additions are vendored and used: window capture-session counts, dimension
bounds, v6 touch operations, client-requested interactive move/resize,
capabilities, the clip box and workspace exposure. Still deliberately unused:
the content clip box (river positions the border frame at the node origin, so a
clip that cuts the left or top edge offsets it; `set_clip_box` is used
instead), xkb modifier watching
(`river_xkb_bindings_seat_v1.modifiers_watch`), output capture-session counts,
`set_presentation_mode`, v7 `notify_next_keyboard_input`, and the xdg-shell
requests tailrace ignores (maximize, minimize, window menu, `use_csd`,
decoration surfaces).
`src/window.rs`, `src/seat.rs`, and `src/output.rs` carry explicit no-op arms
where the generated event enums require them.

The earlier check against river `main` on 2025-10-20 (commit `13752403`) found
`protocol/update.sh main` a no-op with all three files then vendored
byte-identical. The protocol-relevant work between `fd5ea7f` and `dba7e0e` is
the v7 keyboard-input notification and the workspace protocol above; the rest
is compositor-side (ext-transient-seat-v1, river-virtual-keyboard-v1, and
virtual-pointer seat/output fixes) and does not change the vendored interfaces.
What a window manager has to do about it is handle seats that appear and
disappear at runtime; see `docs/architecture.md`.

Verified by blob equality rather than by date, e.g. for the window management
and workspace protocols:

```sh
git hash-object protocol/river-window-management-v1.xml
# b46867d03a59847e4647a0b86394788286fc44bc
git hash-object protocol/river-workspace-v1.xml
# e7403c959b49887d01dacf651aab6d90c5b316dc
git -C <river clone> log --all --find-object=b46867d03a59847e4647a0b86394788286fc44bc
# 4c6595a protocol: add river_seat_v1.notify_next_keyboard_input (v7)
```

## Refreshing

```sh
protocol/update.sh          # upstream main
protocol/update.sh <ref>    # any river branch or commit
```

`update.sh` refreshes every vendored river XML, including
`river-workspace-v1.xml`.

Then build and test: a protocol change is an API change for the code
implementing it, so expect `src/` follow-up work (and check whether the new
revision is still understood by the river build being run). A version bump
fails `river::tests::vendored_protocol_versions_are_reviewed` until the new
events/requests have been reviewed and the pinned expectation updated.
