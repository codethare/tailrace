# Choose the workspace identity model

Type: grilling
Status: resolved
Blocked by: 01

## Question

Should tailrace keep its fixed `[Workspace; 10]` slots, adopt an upstream-style dynamic workspace list, or change the model only enough to support external workspace exposure?

The fixed array is assumed by named workspaces, `focus_workspace_number`, ctl labels, overview, output detach/restore and the test harness. Upstream's dynamic mode removes empty non-focused workspaces and appends an empty tail; it has no equivalent of tailrace's named slots.

Decide the identity model before deciding protocol exposure. If dynamic workspaces are adopted, say how a `[[workspace]]` name keeps a stable identity across insertion, removal and output hotplug, and what happens to numeric workspace bindings. If fixed slots stay, state whether any part of the dynamic model is still worth borrowing.

Evidence: old survey §10 (`d462cad`), tailrace `src/types.rs`, `src/config.rs`, `src/layout/migrate.rs`, upstream `src/workspace.zig` / `src/layout.zig`.

## Answer

Adopt a fully dynamic per-output workspace list, with named workspaces as stable labels on otherwise dynamic workspaces. The model keeps a workspace object's identity in a non-reused `WorkspaceId` and makes position (and therefore numeric workspace references) positional and drifting. Names are optional, globally unique labels bound to the `WorkspaceId`; they move with the workspace and are never reassigned to another workspace. The fixed 10-slot model and named slots are retired.

### Representation and naming (S1)

- `Output` owns a `Vec<Workspace>` and a focused index; `DetachedOutput` and the no-output pool own workspaces without an output.
- Every `Workspace` has a stable `WorkspaceId` (monotonic, never reused for the session), its window list and layout state, and at most one optional `name`.
- `[[workspace]]` is `name` + optional `output`; `slot` is removed. Names are globally unique; aliases and multiple names per workspace are rejected. Rules and bindings resolve a name to its `WorkspaceId`.
- No runtime rename or unset action (N1). A name changes only through config reload (R1a below). The internal `WorkspaceId` is not exposed as a user-facing identity.

### Eager creation and placement (E1)

- At config load, every declared name exists as a workspace. With outputs present, it is placed on its preferred output if that output is attached, otherwise on the primary output with `home_output` set to the preferred output. With no outputs, it lives in the no-output pool; when the first output appears it is assigned by the same rule. `primary` is the first output in the current output order, not the focused output.
- Startup order: declaration order on each output, before that output's trailing empty workspace. Reload creates new names in declaration order before the trailing empty workspace (R1a), preserving existing workspaces' order and positions.
- A declared name whose preferred output is absent is not deferred: it exists on the primary output and moves to the preferred output when that output attaches, by the same home/restore rule as output hotplug.
- `output` is a single preferred output. Multiple fallback candidates are a later extension.

### Tail and numeric positions (T1, A1)

- Each output has exactly one unnamed empty tail. A new tail is appended only when the current tail is used: a window is placed on it, or it receives a name. Focusing the empty tail alone does not append a tail. Named empty workspaces are ordinary workspaces, never the tail; if a named empty workspace ends up last, an unnamed tail is appended below it.
- Normal pruning removes empty and unfocused unnamed workspaces. After pruning, exactly one tail is ensured. If the last two workspaces are both empty and unnamed (possible after a used tail is emptied), the focused one survives if either is focused; otherwise the last survives; the other is removed. A focused empty remains until focus moves, as today.
- No-output pool workspaces have no tail; a tail is created when the workspace is assigned to an output.
- Numeric workspace references are 1-based positions. There is no 10 cap and no config-time rejection of `n > 10`. A numeric reference resolves to `min(n, len)`; when `n` exceeds the list, it addresses the trailing empty workspace. Focus and window moves act on that workspace; a window rule opens there rather than falling back to the focused workspace. Placing a window on the tail uses it and grows a new tail. No intermediate empty workspaces are created.
- `FocusWorkspaceNumber`, `MoveWindowToWorkspaceNumber` and `WorkspaceTarget::Number` share this resolution. Config rejects 0; default bindings remain 1..10. Above/below actions and the `...OrOutput` variants use the live list length. `FocusWorkspacePrevious` is stored by `WorkspaceId`.

### Named identity, reload, and home (R1a, H1, N1)

- A name is bound to its `WorkspaceId` and moves with the workspace across positions and outputs. A workspace never acquires a different name at runtime.
- On config reload, a still-declared name keeps its name, `WorkspaceId`, position and home. Changing only its preferred `output` does not move it; the new preference applies to newly created names. A removed declaration unnames the workspace: if it has windows it survives as an unnamed dynamic workspace; if it is empty and unfocused it is pruned, and a focused empty remains until focus leaves. Re-declaring the name later creates a new named workspace (the old one is unnamed), not a rename. A reload with a rule or binding still referring to a removed name fails validation and keeps the running config.
- `home_output` is the workspace's expected output. Creation sets it to the preferred output, or to the current/primary output when no preference exists. An explicit `MoveWorkspaceToOutput` action or a protocol `assign` updates it to the target output. Merge, restore and plain window activity never change it.
- Named workspaces keep their home across window creation and window moves; only an explicit move/assign changes it. Unnamed workspaces update their home to the current output whenever a window is created on them or moved onto them; an explicit move/assign also updates it. This prevents an unnamed workspace the user has been using on a survivor output from snapping back when a disconnected output returns, while keeping named workspaces attached to their chosen output.
- `primary` is the first output in the current output order. If it is removed, the next first output becomes primary; a returning output is appended and does not reclaim primary unless it becomes first. If no output exists, there is no primary and workspaces live in the no-output pool.

### Cross-output moves, detach, and restore

- Explicit `MoveWorkspaceToOutput*` moves the whole workspace object (`WorkspaceId`, name, window list, layout state) to the target output, inserts it before the target's trailing empty workspace, keeps the source's tail, and follows the moved workspace with focus. Moving the dedicated tail is a no-op. This is the model for both the keybinding action and a protocol `assign`.
- On output removal, the removed output's workspaces merge into the primary surviving output (the first output; not the focused one): append before that output's tail, preserving their relative order, without reordering any other output. The output list is removed in order, not by `swap_remove`.
  **Superseded:** the earlier Q6/X1 wording ("focused surviving output, or the first valid output when the focused output was removed") is superseded by the round-3 H1 decision. The final merge target is always the primary, defined as the first output in the current output order; implementation and tests must follow that, not the old X1 text.
- Every workspace carries `home_output`. Removal does not rewrite it; a workspace that is visiting from another output keeps that other output as home. A user `MoveWorkspaceToOutput`/`assign` updates home to the target. Nested removals preserve the original home.
- Empty and unfocused unnamed workspaces are pruned as part of removal (including the removed output's own tail); named empty workspaces move with the others. The surviving output keeps exactly one tail.
- An output-name memory record stores the removed output's focused `WorkspaceId` and any protocol group state needed by ticket 05; it does not duplicate the workspace lists. When an output with the same name appears, every workspace whose `home_output` is that output moves back, preserving current relative order across outputs, before the returning output's tail; home tags are cleared; one tail is ensured. Internal focus is restored to the saved `WorkspaceId` if it still exists, otherwise the first restored workspace or the tail. Global focus follows the restored workspace if it holds the globally focused workspace; otherwise it follows the returning output only if that output was focused at removal; otherwise it stays put.
- With no surviving output, workspaces remain in the no-output pool / detached memory until an output exists. A same-name output restores directly; a different output merges by the rules above. "Layout preserved" applies to workspaces whose home is still the returning output; unnamed workspaces that adopted a survivor as home stay there by H1.

### Protocol projection boundary (B1)

Ticket 04 records what a client must see semantically if the state is exposed; it does not lock protocol object topology or lifetime. The projection rules are:

- coordinates `[0, position]` (2D, X=0, Y=0-based position), because 1D is a plain list;
- identifier = the name for a named workspace, unset for an unnamed one; name = the name for a named workspace, the 1-based position as a string for an unnamed one;
- `active` is the focused workspace of each output;
- workspace capabilities `activate` and `assign`; group capabilities none; `create_workspace`, `remove`, and `deactivate` are no-ops;
- `assign` moves the workspace to the target output with the move/restore semantics above and does not focus it by itself;
- `activate` focuses the workspace's current output and workspace, does not move it, and does not warp the pointer;
- within one manage batch, assignments are processed before activations.

`[0, position]` must be unique within a group. That makes the projection self-consistent only when groups are per-output; ticket 04 records the coordinate/identifier/name/capability projection, not the group object topology or lifetime. If ticket 05 chooses a different topology (for example a shared group), it must choose coordinates that stay unique within that group. Q7's G1 arrangement (per-output group, activate/assign, `[0, index]`, id=name/null) is guidance for ticket 05, not a 04 lock. The XML binding, manage-sequence placement, field encoding, absent-global degradation and tests also belong to ticket 05.

### Ticket 05 handoff

Ticket 05 must still decide:

- group object lifecycle and topology implementation: one persistent group per output vs niri-style removal/recreation on output disconnect/reconnect, and how a workspace is associated while visiting another output. Q7's G1 answer (per-output group, activate/assign capabilities, `[0, index]`, id=name/null) is guidance for ticket 05, not an identity lock recorded by ticket 04.
- XML/binding, protocol pin refresh (river main now advertises window-management v7), manage-sequence timing, create/update/destroy ordering, and tests.
- exact field mapping and send policy: `set_name`/`set_coordinates`/`set_state`/`set_capabilities` timing, whether the unnamed tail is exported or hidden, how outputless workspaces are held back until assigned, and absent-`river_workspace_manager_v1` degradation.
- requested-action mapping from `activate`/`assign` onto the internal actions above; it must not change the identity, name, numeric, home or tail rules recorded here.
- `WorkspaceId` may be exported only as the protocol's opaque identifier or not at all; it is never a human-readable name.

### Consequences and implementation notes

- `[Workspace; 10]` and `WorkspaceName.slot` are removed; `Output`, `DetachedOutput`/the no-output pool and the test harness move to `Vec<Workspace>`; roughly 200 `workspace_list` references and the `0..10` loops in `layout/mod.rs` and `window.rs` change.
- Focus, `previous_workspace`, overview home and detach focus state must be keyed by `WorkspaceId`; indices are per-pass caches. This is required by M1 and X1.
- Config schema migration: `[[workspace]]` loses `slot`; name uniqueness remains; numeric rule targets lose the upper bound and reject 0; binding validation gains the same rule. ctl labels become `output:position`.
- `empty_workspace_above_first` is not part of this model and remains out of scope; only the trailing empty is guaranteed.
