# Choose open_fullscreen behavior for non-focused workspaces

Type: grilling
Status: resolved

## Question

The adopted `open_fullscreen` window-rule field is evaluated at map time, but tailrace only hands the focused fullscreen window to the compositor. What should happen when a matching window maps to a non-focused workspace or output?

Decide one of:

- make it fullscreen immediately in the background and reconcile when focused;
- store the request and apply it only when the window next gains focus;
- scope the rule to windows that map on the focused workspace/output, and ignore it otherwise;
- reject the rule field or defer it with the other low-risk corrections.

The answer must also say whether a hand-raised fullscreen state and the rule-derived state are distinguishable, and what happens on config reload for an already-mapped window.

## Answer

All five decisions accepted (Q1 B, Q2 A, Q3 A, Q4 A, Q5 A). Nothing is implemented here.

1. **Delayed handoff.** `open_fullscreen` sets `WindowGeom.is_fullscreen` at map time for any workspace or output. The window enters fullscreen state immediately (flag, output-rect layout, `inform_fullscreen`), but `river_window_v1.fullscreen(output)` is sent only when it becomes the globally focused window. A background window is never handed to the compositor: that would give the compositor ownership of geometry and clipping outside the WM's workspace stacking.
2. **No source bit; reload does not replay.** Keep one `is_fullscreen` bool with no rule/manual origin. `ToggleFullscreen` flips it for the focused window, so a manual exit persists. `open_fullscreen` is map-time-only like every other rule field: reload never re-evaluates rules for already-mapped windows and never re-asserts fullscreen.
3. **`snap_to_finish` latch.** Reconcile fullscreen every layout pass instead of only inside `if let Some(finish)`, deduplicating with new `sent_*` caches for the handoff and the informed state. Handoff is a latch set when `is_fullscreen && is_focused`; losing focus does not revoke it. Clearing `is_fullscreen` sends `exit_fullscreen` and clears the latch; output migration/restore and scratchpad stash/show reset it. This fixes the cross-output case where focus changes without a geometry change (`skip_if_at_rest` drops `finish`) and the client `exit_fullscreen_requested` path that currently only clears the flag.
4. **Tests.** Unit: `open_fullscreen` is any-match and reaches `WindowPlacement`. Hotplug: a rule plus `open_on_workspace` onto a background workspace sets the flag and sends no opcode-19 request; focusing that workspace sends exactly one opcode 19 to its home output. A rule plus `open_on_output` while another output is focused maps with no 19; focusing the target output **with no geometry change** then sends exactly one 19 — the regression that catches the finish gate. Repeated manage stays at one request; manual toggle-off sends exit and no new fullscreen; reload does not re-fullscreen a mapped window. Reuse `fullscreen_requests` and add an exit-fullscreen helper.
5. **Scope.** Floating windows honor the rule (floating fullscreen is an existing state). Scratchpad windows ignore it at resolve time: they have no workspace/output home and stash/show already clear fullscreen, so a set flag would only misreport in `ctl windows`.

Glossary consequence: refine `Fullscreen` to separate the WM fullscreen state from the focused-only compositor handoff.
