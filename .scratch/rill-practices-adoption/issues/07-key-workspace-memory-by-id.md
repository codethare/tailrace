# 07: Key focus and workspace memory by identity

**What to build:** Focus history, previous workspace, overview home and detached-output focus refer to workspace identity rather than fragile list positions. Current fixed-slot behaviour remains the observable result.

**Blocked by:** 06 — Expand workspace storage to dynamic collections

**Status:** resolved

- [x] Focus, previous-workspace, overview-home and detach/restore state are keyed by workspace identity; indices remain per-pass caches.
- [x] The existing focus, overview, ctl and output-migration scenarios still pass with unchanged user-visible behaviour.
- [x] Reordering or pruning a workspace list cannot silently retarget a saved focus or previous-workspace reference.
- [x] No dynamic naming, tail or numeric-clamp behaviour is added in this ticket.
