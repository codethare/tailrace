# 10: Expose workspaces through river-workspace-v1

**What to build:** When river advertises the workspace manager, tailrace exposes its dynamic workspaces to workspace clients and accepts activate/assign requests. Without the global, behaviour is exactly as before.

**Blocked by:** 01 — Refresh the protocol pin and derive bind versions; 09 — Add workspace home and output hotplug merge/restore

**Status:** resolved

- [x] With the global present, all group/workspace creation, capability/name/coordinate/state updates and destruction happen inside the manage sequence; without it, no workspace requests are sent and behaviour is unchanged.
- [x] There is one group per output; on output removal, surviving workspace objects are assigned to the surviving group before the old group is destroyed; same-name return reassigns home workspaces; late global arrival backfills.
- [x] Workspace capabilities are activate and assign; group capabilities are none; create/remove/deactivate requests are ignored; assigning the tail is a no-op.
- [x] Export includes the tail, `[0, position]` coordinates, configured names, position strings for unnamed workspaces, and identifiers with the accepted name-or-null rule; un-naming on reload rebuilds the protocol object while keeping internal identity.
- [x] Active is per-output focused workspace; activate focuses the containing output/workspace and restores window focus without moving or warping; assign moves without focusing; a batch applies assigns before activates.
- [x] Four integration scenarios pass: manage-boundary requests, detach/re-add lifecycle, activate/assign ordering including tail no-op, and no-global no-op; unit tests cover name/coordinate/identifier resolution.
