# Proposal

## Why

tailrace currently has no way to keep an auxiliary window out of the scrolling strip and summon it on demand. Moving a window off-screen is not enough: it still occupies a **Column**, still influences focus and the overflow indicator, and is still included in MRU, ctl, and overview. Users need a scratchpad: a hidden global pool of managed windows that can be shown as a floating window on the focused workspace and retracted again.

## What Changes

- Add a single global **Scratchpad** holding **Scratchpad windows** outside every workspace strip. Stashing a window removes it from its strip; showing it makes it a floating window on the focused workspace; retracting hides it back into the pool.
- Support multiple scratchpad windows with one visible at a time. Show takes the next hidden window (LIFO/round-robin); Retract pushes the shown window to the back. `toggle_scratchpad` toggles the shown window, or summons it from another workspace.
- Add `stash_window` and `toggle_scratchpad` keybinding actions, plus `WindowRule.scratchpad = true` for map-time stashing. No command-line or protocol changes.
- Force scratchpad windows to floating when shown; exit fullscreen and clear maximized-to-edges on Stash. Sticky is dormant while stashed.
- Keep hidden windows managed: continue processing `closed`, title, app_id, capture sessions, and dimensions. Ignore fullscreen requests while hidden. Remove hidden windows from MRU; promote on Show.
- Extend ctl with a `scratchpad` flag; `focus <id>` shows a specific hidden scratchpad window. Overview includes shown scratchpad windows but not hidden ones. Indicator excludes them.
- Preserve hidden windows across output hotplug; retract a shown scratchpad window when its output is removed.
- No breaking changes: existing config keys, defaults, protocol usage, and the 178 existing test assertions stay intact.

## Capabilities

### New Capabilities

- `scratchpad`: Global scratchpad membership, Stash/Show/Retract behavior, event and lifecycle handling, ctl/MRU/overview integration, and configuration surface.

### Modified Capabilities

None.
