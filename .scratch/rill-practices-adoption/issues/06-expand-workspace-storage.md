# 06: Expand workspace storage to dynamic collections

**What to build:** Replace the fixed workspace array with per-output dynamic collections and a stable workspace identity, while preserving the current fixed-slot behaviour. This is the expand/prefactor for the workspace refactor; no user-visible workspace semantics change yet.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] Every workspace has a session-stable, non-reused identity, and each output owns a workspace collection rather than a fixed array.
- [x] Output detach/restore and the test harness compile and behave as before under the new storage.
- [x] All existing layout, focus, overview, ctl, migration and rule tests stay green; no user-visible change is introduced.
- [x] The refactor does not add dynamic naming, tail, pruning or numeric-clamping behaviour; those follow in later tickets.
