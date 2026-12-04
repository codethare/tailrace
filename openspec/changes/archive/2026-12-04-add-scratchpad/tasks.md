# Tasks

## 1. Data model and queue

- [x] 1.1 Add the global hidden scratchpad collection and the shown-window membership state to the window manager model; keep hidden windows out of every workspace list.
- [x] 1.2 Add a dedicated scratchpad module with queue operations for stash-front, show-front, retract-back, and show-specific.
- [x] 1.3 Add helpers to find the shown scratchpad window and to resolve a window identifier in either a workspace or the hidden pool.
- [x] 1.4 Add pure unit tests for queue order, one-visible invariant, stash-while-shown, and empty-scratchpad no-op.

## 2. Lifecycle and events

- [x] 2.1 Route closed events for hidden scratchpad windows: remove from the queue, remove from MRU, clear seat/lock references, destroy the proxy, and preserve overview state.
- [x] 2.2 Route title, app_id, capture-session, and dimensions events for hidden windows without making them visible.
- [x] 2.3 Ignore fullscreen and pointer/touch move-resize requests while a window is stashed.
- [x] 2.4 Extend identifier lookup so ctl and focus paths can find hidden scratchpad windows.

## 3. Stash, Show, and Retract transitions

- [x] 3.1 Implement Stash for the focused managed window: remove from the source workspace, fix focus, clear fullscreen and maximized-to-edges, force floating, center a tiled window's floating rectangle, and push to the front of the hidden queue.
- [x] 3.2 Hide hidden scratchpad windows during the layout manage pass, including newly rule-stashed windows, so they cannot flash before their first render.
- [x] 3.3 Implement Show: pop the queue front, place the window as floating on the focused workspace, clamp or center its rectangle for the target output, and update layout.
- [x] 3.4 Implement Retract: remove the shown window from its workspace, fix focus, push to the back of the queue, and hide it in the same manage sequence.
- [x] 3.5 Implement the toggle branches: show when nothing is shown, retract when shown on the focused workspace/output, and summon when shown elsewhere.

## 4. Focus and MRU

- [x] 4.1 Record the prior focused window before Show and restore it on Retract only when it still exists in the current focused workspace/output.
- [x] 4.2 Clear stale prior-focus references when that window closes or a new Show records another one.
- [x] 4.3 Remove stashed windows from MRU, promote them on Show, and invalidate MRU cycles that contain them on Stash or Retract.
- [x] 4.4 Make sticky migration skip scratchpad windows while preserving their sticky flag.

## 5. Configuration and actions

- [x] 5.1 Add `stash_window` and `toggle_scratchpad` keybinding actions with no payload and no default bindings.
- [x] 5.2 Add `WindowRule.scratchpad` with default false; route matching windows from `add_window` into the hidden queue instead of a workspace, ignoring `open_on_workspace` and `open_on_output`.
- [x] 5.3 Update `config.example.toml`, README, and the action documentation without renaming existing keys or changing default bindings.

## 6. Surfaces

- [x] 6.1 Include hidden scratchpad windows in ctl with a `scratchpad` flag and an empty output/workspace field.
- [x] 6.2 Make ctl `focus <id>` show a specific hidden window, retracting any other shown scratchpad window first; keep the existing path for shown windows.
- [x] 6.3 Verify overview includes shown scratchpad windows and excludes hidden ones, and that the indicator excludes both forms.
- [x] 6.4 Add ctl and overview tests for the new rows, flags, and focus behavior.

## 7. Output hotplug

- [x] 7.1 Retract a shown scratchpad window before output-removal migration or detach, fixing the source focus and preserving pool membership.
- [x] 7.2 Preserve hidden windows when the last output disappears and make Show a no-op until an output returns.
- [x] 7.3 Clamp or center the stored floating rectangle when a window is next shown on a different output.

## 8. Verification

- [x] 8.1 Add hotplug tests for hide/show requests, no-flash rule mapping, focus restoration, MRU removal/promotion, ctl focus, overview inclusion, and output removal.
- [x] 8.2 Keep all existing test assertions unchanged; new behavior is covered only by new tests.
- [x] 8.3 Run `cargo fmt -- --check`, the relevant test modules, and the full test suite after implementation.
