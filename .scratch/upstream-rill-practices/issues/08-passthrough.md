# Decide whether to add per-seat passthrough

Type: grilling
Status: resolved

## Question

Should tailrace add a passthrough mode, and should it be global like upstream or per-seat?

Upstream keeps one global `is_passthrough`; while active it disables every xkb and pointer binding except the toggle, and rebuilds that state after keybinding setup. tailrace has multiple seats, per-seat binding lists and an existing setup/rebuild path.

Decide adopt/defer/reject. If adopted, choose the scope (global vs per seat), the action name and config exposure, how the toggle remains available, what happens with pointer operations already in progress, and how reload and new transient seats inherit the state. If rejected, capture the product reason.

Evidence: old survey §10 (`cfa7cee`), upstream `src/main.zig`, `src/seat.zig`; tailrace `src/app.rs`, `src/keybinding.rs`, `src/seat.rs`.

## Answer

- **Verdict: defer.** tailrace does not add passthrough now. (Q1 = B.)
- **Trigger:** a concrete report of a client never receiving a key, or a games/VM/remote-desktop need. Not a backlog item; the form below is what a resumed effort implements.
- **Scope: per seat** (Q2 = A). The flag lives on `SeatState` beside that seat's binding lists. Global scope is rejected because one seat's toggle would disable another seat's only escape key, and upstream's `is_passthrough` is "global" only because upstream tracks one `river_seat` (`src/types.zig:17`, `src/main.zig:221`), not because of a deliberate multi-seat design.
- **Exposure: action only** (Q3 = A). Add `KeybindingAction::TogglePassthrough` (serialized `toggle_passthrough`); no default binding, no ctl verb, no dedicated config section. A ctl verb is excluded because ctl cannot address a seat stably: river seat names are not unique at creation time and change hands.
- **Escape hatch: fail open on rebuild** (Q4 = A). Re-apply each seat's state at the end of `setup_keybindings`/`setup_pointer_bindings`, after the existing overview re-application; if the rebuilt binding set for that seat has no `TogglePassthrough` entry, clear that seat's state instead of stranding it. A hardcoded fallback key and a ctl escape verb are rejected.
- **Pointer/touch ops and meaning** (Q5 = A). Keep the existing `binding_pressed` guard: a toggle pressed during a pointer or touch operation is silently dropped, and activating passthrough changes bindings only, never op state. Passthrough disables bindings only; `focus_follows_pointer` is not suppressed and stays governed by its own config.
- **Overview, lock, layer-shell** (Q7 = A). Passthrough and overview are mutually exclusive per seat: a seat in passthrough cannot enter overview (its binding is disabled); if another seat opens the global overview, the passthrough seat's bindings are suspended for overview navigation and its state restored on exit. Session lock keeps the existing suppression and the state survives lock/unlock. Layer-shell exclusive focus needs no special case.
- **Reload and new seats** (Q6 = A). A per-seat state survives an unrelated reload by being re-applied on the rebuild; each new transient seat starts with passthrough off, with no inheritance from a "focused seat" (tailrace does not track one). Because `needs_setup_bindings` is deferred during ops and overview, a toggle and a pending rebuild resolve with the state at rebuild time.
- **Discoverability** (Q8 = A). No indicator change; log one info line per state change so "keys stopped responding" is diagnosable.
- **Maintenance cost** (Q9 = A). Roughly M: one action variant, the two re-apply sites, overview precedence, the fail-open rule, one `every_action` entry, transient-seat and reload tests, and one README line.
- **Record:** this ticket is the decision record; the map's Decisions list gets one line when the map is next updated. No ADR. `GLOSSARY.md` gains a "Passthrough mode" entry only if the feature is implemented.
- No code, map or other ticket changes.
