# Design

## Context

See `proposal.md` for motivation. The current implementation has no hidden-window state:

- `river_window_v1.hide`/`show` are rendering requests; there are no mapped/unmapped events and `closed` is the only destruction signal.
- `WindowGeom` already has `is_floating` and an absolute floating rectangle; `center_rectangle()` provides the initial floating placement.
- `WindowRule` is evaluated once when a window maps; there is no name-based or runtime rule engine.
- `Output` owns a fixed `[Workspace; 10]`; names are configuration aliases, not runtime workspaces.
- ctl, overview, MRU, and the indicator currently have no visibility concept. Off-screen strip windows remain in their workspace, MRU, ctl, and overview.

The design therefore adds a new management state, not a new protocol feature and not a fake workspace.

## Goals / Non-Goals

**Goals:**

- One global scratchpad shared across outputs and workspaces.
- Multiple stashed windows, one shown at a time, reachable by repeated Show/Retract.
- Stash/Show/Retract preserve the strip model: no reserved columns and no layout gaps.
- Correct interaction with focus, MRU, ctl, overview, indicator, rules, and output hotplug.
- Keep all existing configuration keys, default bindings, protocol usage, and test assertions unchanged.

**Non-Goals:**

- Named scratchpads or a picker UI.
- Multiple visible scratchpad windows.
- Showing scratchpad windows inside the strip.
- A new river protocol, animation, or persistent scratchpad state across tailrace restarts.
- Making hidden scratchpad windows visible in overview.

## Decisions

### 1. Hidden pool plus membership flag; no duplicate ownership

`WindowManager` gets a `scratchpad: Vec<Window>` whose elements are hidden scratchpad windows. Front is the next window to show.

A shown scratchpad window is moved into the focused workspace's `window_list` as a floating window and is marked with a membership flag on `WindowGeom` (for example `is_scratchpad`). It is not present in the hidden pool at the same time. Retract removes it from the workspace and pushes it back into the hidden pool.

Why not keep a flag on a window that remains in its original workspace:

- The "does not occupy the strip" invariant would have to be enforced by filters in every layout, focus, indicator, ctl, overview, and MRU loop.
- A hidden window would still have an index in a strip it no longer occupies, which makes focus fixups and "original strip position" ambiguous.
- A separate pool makes hidden windows naturally absent from workspace iteration; the shown window is a normal floating window.

The flag is still needed while a scratchpad window is shown: that is how `toggle_scratchpad`, output removal, and ctl recognize it as a member rather than an ordinary float.

### 2. One visible window; front/back queue semantics

Hidden queue operations:

| Action | Queue operation |
|---|---|
| Stash a normal window | push front |
| Stash while another scratchpad window is shown | push front; shown window stays |
| Show with nothing shown | pop front |
| Retract the shown window | push back |
| ctl focus a hidden window | remove that window from its queue position and show it |

This gives LIFO selection initially and round-robin reachability over repeated cycles. A shown window is identified by scanning workspace lists for the membership flag; at most one such window may exist. Scanning is O(windows) and avoids a second source of truth that could go stale when a window closes or moves between outputs.

### 3. Stash forces floating and clears transient presentation state

Stash is a manage-sequence operation:

1. Resolve the focused window; if none or it is closing, no-op.
2. If it is already the shown scratchpad window, route to Retract.
3. Remove it from its workspace and fix the source focus index.
4. Record the floating rectangle: keep it if already floating; otherwise use `center_rectangle` on the focused output's `non_exclusive`.
5. Clear fullscreen and maximized-to-edges; force `is_floating`; leave `is_sticky` set but make sticky migration ignore stashed and shown-scratchpad windows.
6. Remove the window identifier from MRU.
7. Push the window to the front of the hidden queue.

Fullscreen is exited with the existing river `exit_fullscreen` request. The action path already ends in `Status::Layout`, so these requests remain inside a manage sequence.

Hidden windows are not iterated by `scroller::apply` or `place_window`. `layout::apply` gains an explicit pass that asks every hidden scratchpad window to `hide` during each manage pass. This keeps a newly rule-stashed window from flashing before its first layout pass and reasserts hide after an output/geometry event without relying on a stale `sent_visible`.

### 4. Show, summon, and Retract

`toggle_scratchpad` is a single action with three observable branches:

- **No shown scratchpad window:** pop the hidden queue's front, move it into the focused workspace as a floating window, set focus, promote its MRU entry, and record the prior focus.
- **Shown window on the focused workspace/output:** Retract it.
- **Shown window elsewhere:** remove it from its current workspace, insert it into the focused workspace, clamp or recenter its floating rectangle for the target output, and focus it. This is the summon branch; no second visible window is created.

`ctl` focus on a hidden identifier is a different operation from toggle: it shows the requested window, not the queue front. It first retracts any other shown scratchpad window, removes the requested window from the hidden queue, and shows it on the focused workspace.

Retract removes the shown window from its workspace, fixes the old workspace's focus index, pushes it to the back of the queue, and restores the prior focus only if that window is still locatable in the current focused workspace/output. It does not jump across workspaces to find a stale prior focus. The prior-focus field is cleared when that window closes or when a new Show records a different one.

### 5. Event routing for a window that is not in a workspace list

`window_event` currently searches output/workspace lists. It gets a branch for the hidden pool before that search:

- `closed`: remove from the queue, remove from MRU, clear seat/lock references, destroy the proxy, and preserve the overview.
- `title`, `app_id`: update the stored window.
- `capture_sessions`: update the stored count; do not alter visibility.
- `fullscreen_requested`, `exit_fullscreen_requested`: ignore while stashed; a later Show always presents the window as floating.
- `dimensions`, pointer/touch move-resize requests: ignore while stashed.

`window_by_id` and ctl lookup must search the hidden pool in addition to workspace lists. The layout/focus helpers that intentionally operate only on workspace membership stay unchanged; a hidden window is not a focus target until it is shown.

A rule-stashed window takes the same hidden-pool path from `add_window`: it is created, marked as a scratchpad member, given a centered floating rectangle, and pushed to the hidden queue instead of inserted into a workspace. It never receives focus at map time.

### 6. Focus and MRU integration

Showing a scratchpad window changes the focused workspace's `focused_window_idx` to the shown window and calls the normal focus/border path. Before insertion, the current focused window proxy is stored as the scratchpad prior focus.

Retract restores that proxy only when it still exists in the current focused workspace/output. Otherwise the normal workspace focus remains; no cross-workspace jump. Closing the prior-focus window clears the field.

MRU invariants:

- Stashing removes the identifier with `mru_remove`, which also invalidates a cycle containing it.
- Showing promotes it with `mru_promote`.
- Retracting removes it again; Alt+Tab never targets a hidden scratchpad window.
- Closing a hidden window follows the same removal path.

### 7. Output removal

Hidden windows live in `WindowManager`, not in an `Output`, so they survive output removal automatically.

Before the existing output-removal migration/close paths run, a shown scratchpad window on the removed output is retracted:

- remove it from its workspace,
- fix the workspace focus index,
- push it to the back of the hidden queue,
- hide it in the same manage sequence.

This prevents `migrate_output_windows`/`detach_output` from treating it as an ordinary floating window, migrating it, or closing it as a replaced detached-output window. If the last output disappears, the pool remains and Show is a no-op until an output is available again. On a later Show, the stored floating rectangle is clamped or centered into the new output.

### 8. ctl, overview, and indicator

- **ctl**: append hidden scratchpad windows after MRU/layout-order windows. Their `output:workspace` field is `-`; flags include `scratchpad`. A shown scratchpad window is listed through its workspace and also carries `scratchpad`. `focus <id>` on a hidden identifier invokes the specific-show path; focus on a shown identifier follows the normal `focus_window` path.
- **overview**: no new enumeration of the hidden pool. A shown scratchpad window is an ordinary floating window in a workspace and remains included; hidden windows are absent by construction.
- **indicator**: no new window source. A shown scratchpad window is floating and already skipped; hidden windows are absent from workspace lists. This satisfies the exclusion requirement without a visibility filter.

### 9. Configuration and actions

- Add `KeybindingAction::StashWindow` and `KeybindingAction::ToggleScratchpad`; both unit variants, serialized as `stash_window` and `toggle_scratchpad`.
- Add no default bindings. The default binding table and every existing default stay byte-for-byte unchanged.
- Add `WindowRule.scratchpad: bool` with serde default false. In `add_window`, any matching rule with `scratchpad = true` selects the rule-stash path. `open_on_workspace` and `open_on_output` are ignored for that window; `default_window_width` and width bounds still size its floating rectangle.
- Configuration reload keeps existing scratchpad membership; rules remain map-time only. Action bindings are rebuilt through the existing reload path.
- Update `config.example.toml`, README, and `GLOSSARY.md`; no existing configuration key is renamed or removed.

### 10. Test seams

The queue and transitions should be testable without a Wayland server:

- pure tests for push front, pop front, push back, show-specific, stash-while-shown, and empty scratchpad no-op;
- unit tests for stash state clearing, rule selection, ctl row formatting, and focus-prior clearing;
- hotplug tests for hide/show requests, focus/MRU, ctl `focus`, overview inclusion/exclusion, output removal, and no-flash rule mapping.

Existing tests are not rewritten. New scenarios use distinct tests; 178 existing assertions remain untouched.

## Risks / Trade-offs

- **Ownership moves:** moving a `Window` between the hidden pool and a workspace invalidates any cached index or proxy. Closed handling, focus restore, seat references, and ctl lookup must be updated atomically with the move.
- **Event routing:** the current workspace-only lookup silently ignores hidden windows; every relevant event must check the pool first or it will leak a proxy or lose lifecycle state.
- **Output removal ordering:** retract must run before migration/close. A late retract would see a migrated or detached window and could lose its scratchpad identity.
- **Hide/show protocol timing:** all requests must stay inside manage/render sequences; rule-stashed windows and keybinding actions must not call `hide` from outside the existing manage path.
- **Focus surprise:** restoring a prior focus across a workspace switch would yank the user; the design deliberately declines that and keeps focus local.
- **Discoverability:** no default binding means the feature is opt-in; README/config examples carry the discoverability burden.
- **ctl semantics:** `focus` now may change visibility for hidden windows. This is documented and limited to the new `scratchpad` state; normal windows keep current behavior.
- **No fullscreen while stashed:** an application may request fullscreen while hidden and see it ignored. This is the cost of keeping Show uniformly floating.
