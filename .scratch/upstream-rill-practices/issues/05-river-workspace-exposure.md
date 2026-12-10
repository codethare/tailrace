# Decide whether to expose workspaces through river-workspace-v1

Type: grilling
Status: resolved
Blocked by: 01, 04

## Question

Should tailrace implement `river_workspace_v1` so workspace state is visible to `ext-workspace-v1` clients and workspace activation requests can reach tailrace?

Upstream `2c973a6` binds `river_workspace_manager_v1`, creates a workspace group per output, creates/names workspace objects and handles `activate_requested`. tailrace has no workspace protocol and its workspaces are internal fixed slots.

Decide whether this is a required integration, a defer, or a reject. Account for the chosen workspace identity model (ticket 04), whether the group should be per output or shared, what `active`/coordinates mean for named slots, how a requested activation maps to tailrace's focus state, and what happens when `river_workspace_group_v1` is absent. If the protocol is adopted without dynamic workspaces, state that deliberately.

Adoption hazards from the updated survey: upstream creates the group/workspaces from the output event, outside the manage sequence the protocol requires; and tailrace drops `Output` and restores workspaces from `DetachedOutput` by name, so the decision must name whether a group is recreated or re-associated on hotplug. Tailrace's protocol pin (`fd5ea7f`) predates river main's WM protocol v7; refresh it before any implementation, and note that rill's XML is byte-identical to river main's.

Evidence: upstream `protocol/river-workspace-v1.xml`, `src/workspace.zig`, `src/output.zig`, `src/main.zig`; tailrace `protocol/README.md`, `src/output.rs`, `src/wm.rs`, `src/layout/migrate.rs`.

## Answer

Adopt `river-workspace-v1` as an optional integration, not a hard dependency. Bind `river_workspace_manager_v1` v1 when it is advertised, export the dynamic per-output workspace state, accept `activate`/`assign` requests, and degrade to exactly today's behaviour when the global is absent. This ticket records the decision only; implementation is a later effort.

### Group topology and hotplug lifecycle

- One `river_workspace_group_v1` per output. A shared group is rejected because it would make `assign` unable to name a target output and make `active` multi-valued; a no-output-pool group is rejected because it has no associated `wl_output` and offers no coherent `assign` target.
- Groups follow output records: create a group and its workspace objects inside `layout::apply` when an output first needs them; on output removal, `assign` every surviving workspace proxy to the surviving output's group before destroying the removed group; on same-name output return, recreate the group and `assign` home workspaces back. When all outputs are lost, destroy the groups and rebuild later, as ticket 04's outputless workspaces are not exported.
- Workspace handles therefore survive while any group survives; group handles still churn across hotplug. The implementation must order `assign` before the old group's `destroy`, and refresh coordinates, names and state in both groups.

### Capability surface

- Workspace capabilities: `activate|assign`. Group capabilities: none. The trailing empty workspace also carries `assign`, but an `assign` on the tail is a no-op rather than a dynamic per-position capability change.
- `deactivate`, `remove` and `create_workspace` are not granted; `deactivate_requested`, `remove_requested` and `create_workspace_requested` are ignored even if a client sends them without the capability.

### Export surface, naming, identifier and coordinates

- Export every workspace, including the trailing empty tail; set neither `urgent` nor `hidden`.
- Coordinates are `[0, position]`, unique within the per-output group.
- `name` is the `[[workspace]]` label for a named workspace and the 1-based position as a string for an unnamed one.
- `identifier` is the name for a named workspace and null for an unnamed one. It is fixed at `create_workspace`, and the protocol has no `set_identifier`; therefore a reload that removes a declaration and unnames a workspace destroys and recreates its protocol object, while its internal `WorkspaceId` is unchanged. A stale identifier is never kept.

### Active, activation and assignment semantics

- `active` means the focused workspace of each output, independent of which output holds global keyboard focus.
- `activate_requested` focuses the workspace's current output and the workspace, restores that workspace's remembered window focus, does not move the workspace, and does not warp the pointer.
- `assign_requested` moves the workspace to the target group's output without focusing it.
- Within one manage batch, assignments are applied before activations. Requests naming an unknown or inert group/workspace are ignored.

### Manage-sequence timing and absent-global degradation

- All group/workspace creation, updates and destruction happen inside `layout::apply`, within the manage sequence. Publish only changed `capabilities`/`name`/`coordinates`/`state` once per pass, after internal merge/prune/tail handling has settled.
- `activate_requested`/`assign_requested` only enqueue intents, consumed at the start of the next manage sequence in assign-then-activate order. They never call `manage_dirty` themselves.
- Without `river_workspace_manager_v1`, all protocol work is skipped and behaviour is unchanged. If the global appears later, the next manage sequence backfills groups for existing outputs.
- The updated survey's "output event is outside the manage sequence" is corrected: river emits the output event during `manageStart` before `manage_start`, so rill's requests are accepted by the current compositor. Tailrace still creates objects in `layout::apply`, never in the output event, to keep restore, dimensions and name ordering deterministic.

### Protocol pin and tests

- Refresh the pin from river `fd5ea7f` to `dba7e0e` (or the main commit whose workspace XML matches at implementation time): add `river-workspace-v1.xml`, raise the window-management XML to v7, and update `protocol/update.sh` and `protocol/README.md` in the same change. Binding follows the generated v7 as adopted by ticket 06, so the minimum river becomes `dba7e0e`; v7 adds only the unused `river_seat_v1.notify_next_keyboard_input`.
- Acceptance tests: four mini-server integration tests — (1) all create/`output_add`/`create_workspace`/`set_*` requests for a new output occur between `manage_start` and `manage_finish`; (2) output detach/re-add covers group lifecycle, workspace assignment and coordinates; (3) `activate`/`assign` mapping and assign-before-activate ordering, including assign-on-tail as a no-op; (4) no-global no-op with no requests and unchanged behaviour — plus unit tests for name/coordinate/identifier resolution. The workspace global is optional in the mini-server and the manage boundary is recorded.

### Handoff

This ticket decides only. XML vendoring, the pin refresh (its first task), protocol fields on `Output`/`Workspace`, publishing, request handling and the tests above belong to a later implementation ticket; no separate prerequisite ticket is required. Nothing is implemented here.
