# Adopt the selected upstream rill practices

Status: ready-for-agent

## Problem Statement

tailrace currently has a fixed ten-slot workspace model, no external workspace visibility, no keyboard-layout override, and a few layout/rule edges where a client or configuration can produce surprising behaviour. Upstream rill has evolved useful practices, but copying its stack model, vertical layout, or Zig-specific implementation would conflict with tailrace's flat per-window strip and add large maintenance cost. I need one coherent implementation plan that takes only the practices that fit tailrace, without silently widening the product.

The concrete gaps are:

- workspaces are fixed slots rather than stable, dynamic objects; named workspaces are selectors over slots rather than stable labels;
- bars and workspace switchers cannot see or control tailrace workspaces through the river workspace protocol;
- a global or per-binding XKB layout override is unavailable, so multi-layout users lose Super bindings on a non-Latin layout;
- a client that ignores its proposed size can overlap neighbours instead of being clipped to its slot;
- `open_fullscreen` and `open_maximized` rule fields are missing, and background fullscreen has no defined handoff rule;
- negative width bounds, inconsistent pointer/keyboard resize minima, and weakly checked default-config drift are small correctness gaps;
- protocol bind versions are hand-maintained instead of derived from the generated interfaces.

## Solution

Adopt the selected practices as one spec:

1. Replace the fixed workspace array with a dynamic per-output workspace list. Numeric workspace references become positional and clamp to the trailing empty; names are stable optional labels bound to an opaque `WorkspaceId`; named workspaces survive emptiness; reload can unname removed declarations; output hotplug merges workspaces into the primary output and restores them by home.
2. Optionally expose the dynamic workspace state through `river-workspace-v1`, with per-output groups, assign-before-activate semantics, full export including the tail, and graceful behaviour when the global is absent.
3. Add global and per-keybinding XKB layout overrides using the upstream field names and a three-state per-binding value.
4. Clip client content to the slot's content rectangle while keeping output-edge clipping on the existing clip box.
5. Add `open_fullscreen` and `open_maximized` window rules, with delayed compositor handoff for background fullscreen.
6. Harden width validation/resize minima, add full default-config equality, derive protocol bind versions, and add the missing unequal-width swap regression.
7. Reject upstream stacking and vertical scrolling, and defer passthrough; no part of those models is implemented here.

## User Stories

1. As a tailrace user, I want workspaces to be stable objects rather than fixed slots, so that creating and removing workspaces does not force me back into a ten-slot model.
2. As a tailrace user, I want numeric workspace shortcuts to address the current position, so that `workspace 2` means the second workspace on the output even when positions drift.
3. As a tailrace user, I want a numeric shortcut beyond the current list length to land on the trailing empty workspace, so that I can reach a new workspace without a separate create command.
4. As a tailrace user, I want focusing or moving to a missing numeric position to use the tail rather than creating a chain of empty workspaces, so that the workspace list stays bounded.
5. As a tailrace user, I want exactly one unnamed empty tail per output, so that there is always one obvious place for a new window.
6. As a tailrace user, I want the tail to become a normal workspace when a window lands on it and a new tail to appear, so that I can keep opening windows without pre-creating workspaces.
7. As a tailrace user, I want empty focused workspaces to remain until focus leaves, so that I can temporarily clear an area without it disappearing.
8. As a tailrace user, I want empty unfocused unnamed workspaces to be pruned, so that the list does not accumulate abandoned empties.
9. As a tailrace user, I want named workspaces to survive emptiness, so that a named destination does not disappear while I am using another one.
10. As a tailrace user, I want a workspace name to stay attached to the same workspace as it moves, so that `browser` always means the same windows.
11. As a tailrace user, I want names to be unique and free of aliases, so that name-based bindings and rules have one unambiguous target.
12. As a tailrace configuration author, I want declared workspace names to exist eagerly, so that a binding or rule referring to a name works without a prior manual creation step.
13. As a tailrace configuration author, I want a declared name whose preferred output is absent to live on the primary output, so that the name still exists and moves home when the output returns.
14. As a tailrace configuration author, I want `[[workspace]]` to lose `slot`, so that names are labels rather than hidden fixed-slot selectors.
15. As a tailrace configuration author, I want numeric workspace targets to reject zero and no longer reject numbers above ten, so that validation reflects dynamic positions.
16. As a tailrace user, I want above/below and `...OrOutput` navigation to use the current workspace list, so that dynamic workspaces remain navigable.
17. As a tailrace user, I want `previous workspace` to remember a workspace identity rather than an index, so that insertion and pruning do not make it jump to a different workspace.
18. As a tailrace user, I want moving a workspace to another output to move the whole workspace and follow it with focus, so that the command has a predictable result.
19. As a tailrace user, I want moving the dedicated tail to be a no-op, so that I cannot create an output without a tail.
20. As a tailrace user, I want output removal to merge that output's workspaces into the primary output without disturbing other outputs, so that unplugging a monitor does not reshuffle the rest of the desktop.
21. As a tailrace user, I want workspaces whose home is a removed output to move back when that output returns, so that a reconnected monitor restores its previous layout.
22. As a tailrace user, I want named workspaces to stay attached to their home output unless I explicitly move them, so that window activity does not cause them to drift.
23. As a tailrace user, I want unnamed workspaces to follow the output where I use them, so that they do not snap back to a disconnected display.
24. As a tailrace user, I want output restoration to restore the remembered focused workspace when it still exists, so that reconnecting a display returns me to where I was.
25. As a tailrace user, I want removing a workspace declaration on reload to unname the workspace and prune it only if empty and unfocused, so that reload can clean up configuration without destroying live windows.
26. As a tailrace user, I want reload to leave existing names, identities, positions and homes alone, so that editing an unrelated setting does not rearrange my desktop.
27. As a tailrace configuration author, I want a reload that still references a removed name to fail loudly, so that a typo cannot silently degrade a binding or rule.
28. As a tailrace user, I want no runtime rename/unset action, so that workspace identity is not mutated by an accidental keybinding.
29. As a bar or workspace-switcher author, I want tailrace to expose workspace names, coordinates, active state and identifiers through `river-workspace-v1`, so that I can show and switch workspaces.
30. As a bar or workspace-switcher author, I want workspace activation to focus the containing output and restore that workspace's remembered window focus, so that selecting a workspace works like clicking it in tailrace.
31. As a bar or workspace-switcher author, I want assigning a workspace to an output to move it without changing focus, so that drag-and-drop workspace movement is not a focus command.
32. As a bar or workspace-switcher author, I want assign requests processed before activate requests in one batch, so that move-then-activate has a defined result.
33. As a bar author, I want the trailing empty workspace exported, so that I can show the workspace a new window will use.
34. As a bar author, I want a clear identifier/name distinction, so that display labels and opaque identity are not conflated.
35. As a tailrace user without the river workspace global, I want the window manager to keep working exactly as before, so that the feature is optional rather than a new hard dependency.
36. As a multi-layout user, I want a global XKB layout override for all bindings, so that Super shortcuts keep working after switching to another layout.
37. As a multi-layout user, I want a per-binding `disabled` choice, so that one layout-specific key can still follow the active layout.
38. As a multi-layout user, I want a per-binding layout index, so that keys that exist only in another layout can be bound.
39. As a multi-layout user, I want the same behavior on every seat, so that a transient remote/VM seat does not silently ignore my binding configuration.
40. As a tailrace user, I want reloading to rebuild and reapply the override, so that deleting it cannot leave a stale pin behind.
41. As a tailrace user, I want a client that ignores its proposed content size to be clipped at the slot's right/bottom content edge, so that it cannot overlap its neighbours.
42. As a tailrace user, I want the output-edge clip to remain unchanged, so that the existing border-band behavior at the screen edge does not regress.
43. As a tailrace user, I want content clipping to follow the slot during an interactive resize, so that dragging a window cannot expose its old content outside the new bounds.
44. As a tailrace user, I want fullscreen windows to skip content clipping, so that no stale clip value survives while the compositor owns the geometry.
45. As a tailrace user, I want an `open_fullscreen` window rule, so that a kiosk or game window can start fullscreen.
46. As a tailrace user, I want a rule-derived fullscreen window on a background workspace to become fullscreen only when focused, so that it does not cover the current workspace.
47. As a tailrace user, I want a background fullscreen window on another output to hand off when I focus that output even if its geometry does not change, so that the state is not lost.
48. As a tailrace user, I want a manual fullscreen toggle to override the rule-derived initial state and survive reload, so that reload does not undo my choice.
49. As a tailrace user, I want an `open_maximized` window rule to fill the column width for tiled windows, so that a rule can open a maximized column.
50. As a tailrace user, I want `open_maximized` to be ignored for floating and scratchpad windows, so that it cannot accidentally fill a floating window.
51. As a tailrace user, I want floating windows to still support `open_fullscreen`, so that the existing floating-fullscreen combination is preserved.
52. As a tailrace user, I want scratchpad windows to ignore `open_fullscreen`, so that a hidden window does not report a misleading fullscreen flag.
53. As a tailrace configuration author, I want negative `min_width`/`max_width` values rejected at parse time, so that a typo cannot disable the slot floor.
54. As a tailrace user, I want a slot never narrower than twice the border width, so that a zero-content window cannot disappear.
55. As a tailrace user, I want pointer/touch resizing to use the same minimum as keyboard resizing, so that dragging a window cannot make it vanish.
56. As a tailrace maintainer, I want the example configuration checked for full equality with the defaults, so that a drifted example is caught by tests.
57. As a tailrace maintainer, I want protocol bind versions derived from generated interfaces, so that XML updates cannot leave stale literal versions.
58. As a tailrace maintainer, I want an unequal-width window-swap regression test, so that right-edge alignment stays protected.
59. As a tailrace user, I want the window-rule precedence to remain per-field first-match with `floating`/`scratchpad`/`open_fullscreen` any-match, so that combining rules stays predictable.
60. As a tailrace user, I want content bounds and rule fields to be documented together, so that I can tell which fields combine and which replace.

## Implementation Decisions

### Workspace model

- Replace the fixed workspace array with a per-output dynamic list. Each workspace has a session-stable, never-reused `WorkspaceId`, its window list and layout state, an optional globally unique name, and a `home_output`.
- `[[workspace]]` contains `name` and an optional preferred `output`; `slot` is removed. Names are unique; aliases and multiple names per workspace are rejected. A name resolves to a `WorkspaceId`; it is never reassigned at runtime.
- Declared names are created eagerly. With outputs present, a name goes to its preferred output when attached, otherwise to the primary output with `home_output` set to the preferred output. With no output, it lives in a no-output pool. When the first output appears, the same rule assigns it.
- Startup and reload create declared names in declaration order, before the trailing empty workspace. Reload preserves existing names, `WorkspaceId`s, positions and homes. Changing only a name's preferred output does not move an existing workspace; the new preference applies to later creations.
- Reload removes a declaration by un-naming the workspace. If it has windows it remains as an unnamed dynamic workspace; if empty and unfocused it is pruned; a focused empty remains until focus leaves. Re-declaring the name creates a new named workspace, not a rename. A reload with a rule or binding still referring to the removed name fails validation and keeps the running configuration.
- Each output has exactly one unnamed empty tail. The tail becomes a normal workspace when a window is placed on it or it receives a name; a new unnamed tail is appended. Focusing the tail alone does not append a tail. Named empty workspaces are ordinary workspaces and never the tail; an unnamed tail is appended after a named empty at the end.
- Prune empty and unfocused unnamed workspaces. After pruning, ensure exactly one tail. If the last two workspaces are both empty and unnamed, keep the focused one when one is focused, otherwise keep the last; remove the other.
- Numeric workspace references are 1-based positions; there is no upper bound and config rejects only zero. Resolve a number to `min(n, len)`. Focus and window moves act on that workspace; a window rule opens there rather than falling back to the focused workspace. A window placed on the tail consumes it and grows a new tail. No intermediate empty workspaces are created.
- `FocusWorkspaceNumber`, `MoveWindowToWorkspaceNumber` and numeric window-rule targets share that resolution. Default bindings remain 1..10. Above/below and `...OrOutput` actions use the live list length. `FocusWorkspacePrevious` stores a `WorkspaceId`.
- `MoveWorkspaceToOutput*` moves the whole workspace object to the target output, inserts it before that output's tail, keeps the source's tail, and follows the moved workspace with focus. Moving the dedicated tail is a no-op. A protocol assign uses the same move semantics but does not focus.
- On output removal, merge the removed output's workspaces into the primary surviving output (the first output, not the focused one), before its tail, preserving relative order and not reordering other outputs. Remove the output in order, not by swap-remove. Prune empty/unfocused unnamed workspaces, including the removed output's tail. Named empty workspaces migrate.
- `home_output` is set at creation to the preferred or current/primary output, and changed only by an explicit move/assign. Named workspaces keep home across window activity and moves; unnamed workspaces adopt the current output when a window is created on them or moved onto them. Merge/restore do not rewrite home. Nested removals preserve the original home.
- Store output-name memory for the removed output's focused `WorkspaceId` and protocol group state; do not duplicate workspace lists. When the same output name returns, move every workspace whose home is that output back, preserving relative order, clear home tags, and ensure one tail. Restore internal focus to the saved `WorkspaceId` when present, otherwise the first restored workspace or tail. Global focus follows the restored workspace if it holds the globally focused workspace; otherwise it follows the returning output only when that output was focused at removal; otherwise it stays.
- With no surviving output, workspaces remain in the no-output pool or detached memory. A same-name output restores directly; a different output merges by the same rules.
- Focus, `previous_workspace`, overview home and detach focus state use `WorkspaceId`; indices are per-pass caches. ctl labels become `output:position`.

### Workspace protocol projection

- Bind `river_workspace_manager_v1` when advertised; skip all protocol work when absent and backfill if it appears later.
- Use one group per output. Create groups and workspace objects inside the layout pass for an output; on removal, assign surviving workspace proxies to the surviving output's group before destroying the old group; on same-name return, recreate and assign home workspaces back. When all outputs are lost, destroy groups and rebuild later; outputless workspaces are not exported.
- Workspace capabilities are `activate|assign`; group capabilities are none. Do not grant `deactivate`, `remove` or `create_workspace`; ignore those requests. The tail also carries `assign`, but assigning the tail is a no-op.
- Export every workspace, including the trailing empty tail. Coordinates are `[0, position]`, unique within the per-output group. Name is the configured label for named workspaces and the 1-based position string for unnamed ones. Identifier is the name for named workspaces and null for unnamed ones.
- Because identifier is fixed at creation, a reload that unnames a workspace destroys and recreates its protocol object while keeping the internal `WorkspaceId`. Never retain a stale identifier.
- `active` is each output's focused workspace, independent of global keyboard focus. `activate` focuses the workspace's current output and workspace, restores its remembered window focus, does not move it and does not warp the pointer. `assign` moves it without focusing. Process assignments before activations in a batch; ignore unknown/inert targets.
- All creation, updates and destruction happen inside the layout pass and manage sequence. Publish only changed capability/name/coordinate/state values after internal merge/prune/tail handling settles. Queue protocol requests as intents and consume them at the start of the next manage sequence; never call a manage-dirty path from the request event.
- Refresh the protocol pin to river main at `dba7e0e` (or the matching workspace XML at implementation time), add the workspace XML, raise window-management XML to v7, and update the protocol provenance/update script in the same change. Binding follows the generated v7; v7 adds only the unused next-keyboard-input event.
- Extend the fake compositor with an optional workspace global and the new opcode records; existing tests must continue without it.

### XKB layout overrides

- Add top-level `keybindings_layout_override` (optional unsigned index) and per-binding `layout_override` with `"inherit"` (default), `"disabled"`, or `{ index = N }` (zero-based unsigned).
- Omitted global means no override; omitted per-binding means inherit. Negative/non-integer values fail parsing. Do not validate an index against the user's layout count; document that xkbcommon/river bring an out-of-range index back into range.
- One configuration applies to every seat. The per-binding index is interpreted against each keyboard's own layout list.
- Apply `set_layout_override` after binding creation and before enabling it, inside the existing setup-bindings manage phase. Reuse the existing reload and new-seat rebuild paths; do not add a new lifecycle.
- Destroy/recreate the whole binding list on reload so removing the global leaves no stale pin. A reload that fails parsing keeps the running configuration, including overrides.
- Document that a global pin can make the reload binding unreachable and that `disabled` is the escape hatch. Duplicate key/modifier entries keep first-match resolution.

### Content clipping

- Send `set_content_clip_box(0, 0, content_w, content_h)` where content dimensions are the current window dimensions minus twice the border, floored at zero. Origin is always zero.
- Send content clipping from both normal placement and interactive pointer/touch operations. Keep output-edge clipping on the existing clip box; keep the content-rect show/hide rule unchanged. Fullscreen windows skip content clipping.
- Send on every placement/op from current geometry, including while a window is captured; do not gate on the dimensions cache. Deduplicate with a dedicated sent-content-clip cache. Skip fullscreen so a stale non-zero value is not left behind.
- Update the opcode documentation and architecture notes to distinguish slot content clipping from output-edge clipping.

### Window rules and fullscreen

- When a rule combines a named `open_on_workspace` with `open_on_output`, the name wins: the name is bound to one workspace identity, so the output is ignored. A numeric `open_on_workspace` keeps explicit `open_on_output` precedence.
- Add `open_fullscreen` and `open_maximized` booleans to the rule schema. `open_fullscreen` is any-match like `floating`/`scratchpad`; `open_maximized` is any-match for tiled windows.
- `open_maximized` sets the tiled column proportion to 1.0. It is ignored for floating and scratchpad windows and does not use maximized-to-edges. Do not add a separate maximized flag or preserve the previous width; a later `ToggleMaximizeColumn` may go to the preset width.
- `open_fullscreen` sets the fullscreen state at map time for any workspace/output. The compositor handoff happens only when the window is the globally focused window. A background workspace or output never gets immediate compositor ownership.
- Keep one fullscreen boolean with no rule/manual origin. A manual toggle changes it and persists through reload. Reload does not re-evaluate rules for already-mapped windows.
- Reconcile fullscreen every layout pass, outside the geometry-finish gate. Deduplicate handoff and informed state with sent caches. Handoff is a latch: set when fullscreen and focused; losing focus does not revoke it. Clearing the flag sends exit-fullscreen and clears the latch. Reset on output migration/restore and scratchpad stash/show.
- Floating windows honor `open_fullscreen`; scratchpad windows ignore it at resolve time.
- Update the glossary to distinguish the WM fullscreen state from the focused-only compositor handoff.

### Width, resize and default configuration

- Reject negative `min_width`/`max_width` in rule parsing; zero remains no bound. Keep the existing same-rule minimum <= maximum validation. Cross-rule merged minimum > maximum remains runtime-dependent; minimum wins by design.
- Make the two-times-border floor explicit in the width calculation so a negative client hint cannot defeat it. A slot below that floor is floored; the content-clip zero-size meaning is not used for a live window.
- Pointer and touch resize clamp floating windows to twice the border, matching keyboard resize. A floating window cannot be dragged to zero size.
- Compare the parsed example configuration to the full default configuration for equality; future non-default example values must stay commented.
- Derive the three protocol bind versions from generated interface version fields instead of literals. The XML becomes the source of truth; a later protocol bump must still be reviewed for unimplemented events/requests. The fake-compositor opcode tables remain out of this change.
- Add an unequal-width window-swap regression for left and right moves, pinning right-edge alignment; fix the anchor formula only if the test exposes a defect.

## Testing Decisions

Good tests observe external behaviour: resulting workspace/focus state, window geometry and protocol request sequences. They do not assert private helpers, index arithmetic implementation, or incidental ordering that the contract does not require.

Use two pre-agreed seams:

- **Primary integration seam:** the existing in-process fake compositor (`Session`/`MiniServer`) drives the real application state, manage cycle and request log. Extend it only with the optional workspace global and opcode records needed by this spec.
- **Pure seam:** existing configuration parsing and window-rule resolution unit tests cover schema, validation and rule merging. Do not create per-feature production test adapters.

Test decisions:

- Workspace model: named eager creation, declaration order, preferred/primary fallback, no-output pool, tail consumption, last-two-empty pruning, numeric clamping, name uniqueness, reload unname, home updates, explicit moves, output merge/restore, focused-`WorkspaceId` restore, ctl/overview/previous behavior.
- Workspace protocol: requests occur inside the manage sequence; output detach/re-add assigns before destroying; activate/assign mapping and assign-before-activate order; tail assign no-op; no-global no-op; identifier rebuild after unname; changed-field publishing.
- Layout overrides: parse tests for all three binding forms and the global key; request-log ordering after binding creation and before enable; reload removes/reapplies; transient seat inherits; first-match duplicates.
- Content clipping: both edges cut on each axis; content clip origin and content dimensions; output-edge clip remains; interactive resize sends the new clip; fullscreen skips; capture does not gate it; rewrite the old prohibition test.
- Window rules: `open_fullscreen`/`open_maximized` unit matrix; background fullscreen sends no handoff until focus; cross-output focus with no geometry change sends exactly one handoff; repeated manage is idempotent; manual toggle sends exit; reload does not replay; floating honors and scratchpad ignores fullscreen; tiled-only maximized.
- Low-risk: negative bounds parse errors; explicit border floor; pointer/touch minimum; example-config equality; generated bind versions; unequal-width swap regression.
- Use the existing request-log helpers (`fullscreen_requests`, `count_requests`, `requests_for`-style assertions) and add an exit-fullscreen helper only if needed.
- A test that asserts "no request" must also prove the state change that should have produced it; do not assert absence after a bare state poke.

## Out of Scope

- Upstream stacking and any tailrace-native stack/grouping feature; the flat per-window strip stays.
- Vertical scrolling, per-output direction, `AxisRect`, `Direction`, and axis-neutral action families; deferred behind a real portrait/rotated-output need.
- Output-only vertical direction as a halfway implementation.
- Per-seat passthrough; deferred behind a concrete client-input or games/VM/remote-desktop need.
- `empty_workspace_above_first`, multiple preferred-output candidates, and workspace aliases.
- Runtime workspace rename/unset actions.
- Protocol `create_workspace`, `remove`, `deactivate`, or workspace-group capabilities.
- Zig-specific build, allocation/deinit and naming work.
- Upstream animations; tailrace has none by design.
- Upstream parity for its own sake.
- Any practice recorded as defer/reject in the upstream-rill decision map.

## Further Notes

- Decision evidence: `.scratch/upstream-rill-practices/map.md` and its resolved tickets; the updated survey is on the pushed `research/upstream-rill-2c973a6` branch at `e8fbb22`. The branch is evidence only and is not merged.
- The workspace model is the structural change; implement it before the protocol projection, and keep the protocol integration optional and backfillable.
- `open_maximized` deliberately loses the previous width; this was accepted as the closest tailrace analogue of upstream's stack maximization.
- The generated bind-version change and the protocol pin refresh must land together with the workspace XML; the minimum river version becomes the pinned commit.
- The example configuration must keep non-default values commented once the full-equality test lands.
- The dynamic workspace migration touches many existing assumptions; existing behaviour that is not explicitly changed by this spec remains a regression concern.
