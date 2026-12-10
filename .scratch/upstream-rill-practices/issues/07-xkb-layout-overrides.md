# Decide whether to add XKB layout overrides

Type: grilling
Status: resolved

## Question

Should tailrace support upstream `a159286`'s global and per-keybinding XKB layout override?

Upstream adds `keybindings_layout_override` and a per-binding `inherit` / `disabled` / `index` choice, then calls `set_layout_override` on the river xkb binding. Tailrace has per-seat keybinding setup and its own config defaults; it currently has no such setting.

The updated survey calls this a small adopt candidate: tailrace's binding rebuild already runs inside the manage cycle, so the manage-only `set_layout_override` request is conformant; the index is not validatable client-side. Decide whether this is useful for tailrace's users, and if so whether it should be global only, per binding, or both. Name the config-key compatibility policy, the per-seat behavior, and how the override interacts with reload and keybinding setup. If rejected, say why; do not add a speculative config knob.

Evidence: upstream `docs/Config.md`, `docs/Keybindings.md`, `src/keybinding.zig`, `src/types.zig`; tailrace `src/keybinding.rs`, `src/config.rs`, `src/actions.rs`.

## Answer

All seven decisions accepted; this ticket records the decision only. Nothing is implemented here.

1. **Adopt both scopes.** Add a top-level `keybindings_layout_override: ?u32` and a per-binding `layout_override`; do not stop at global-only (no escape hatch for layout-specific bindings) or per-binding-only (the built-in 60+ binding list could not be made layout-independent without replacing it wholesale). The default list is covered by the global setting; `disabled` lets one binding follow the active layout.
2. **Names copied from upstream.** `keybindings_layout_override` and `layout_override`, corrected from upstream's `docs/Config.md` typo `keybingings_layout_override`. TOML has no `null`: an omitted global key means no override; an omitted per-binding value means `inherit`. The README/config.example.toml documentation follows the existing top-level option table.
3. **Enum shape copied literally, not adapted.** `layout_override = "inherit"` (default, also accepted explicitly) / `"disabled"` / `{ index = 0 }`: upstream's `LayoutOverride` union mapped through tailrace's documented serde convention (unit variants as strings, payload variants as one-key tables, `src/actions.rs:36-41`). The index is a 0-based `u32`; negative or non-integer values are parse errors.
4. **Out-of-range indices accepted.** No parse or setup validation and no warning: the client cannot know the user's layout count, and the config must stay portable across machines. Document that river stores the index and xkbcommon brings an out-of-range layout back into range for the key (wrap/fallback per its out-of-range policy), so it is not a silent no-match — correcting the survey's inference. A hard `>= 32` bound is rejected as an xkbcommon implementation detail.
5. **One configuration for every seat.** `setup_keybindings` already rebuilds per seat, so the same global and per-binding overrides apply to physical and transient seats alike; no per-seat config axis is added. The index is interpreted against each keyboard's own layout list, which tailrace cannot see or equalise.
6. **No new lifecycle path.** Send `set_layout_override` in `setup_keybindings` after `get_xkb_binding` and before `enable`, inside the manage `Status::SetupBindings` sequence, satisfying the protocol's manage-only rule. Reload's existing `needs_setup_bindings` flag and the seat-add flag re-apply it; the whole list is destroyed and recreated, so removing the global leaves no stale pin, and a parse error keeps the running overrides. Document that a global pin can make `ReloadConfig` unreachable and that `disabled` is the escape hatch.
7. **First-match consequence accepted.** river matches the first binding in list order (no_translate first, then translate), so duplicate key/modifier entries with different overrides resolve to the earlier config entry; tailrace adds no duplicate validation.

Handed off as a later implementation candidate (not implemented here): `Config::keybindings_layout_override`, `Keybinding::layout_override` with a `Default = inherit`, the request in `src/keybinding.rs`, README/config.example.toml docs, config-parse tests, and a hotplug request-log test asserting `set_layout_override` (opcode 1) with its `u32` argument. No change to the `src/hotplug.rs` opcode tables or the protocol.
