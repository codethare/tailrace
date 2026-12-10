# 04: Add XKB layout overrides

**What to build:** Multi-layout users can keep bindings working across layouts with an optional global override and a per-binding override. The override is applied per seat during the existing binding setup and survives reload/transient seats.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] Top-level `keybindings_layout_override` and per-binding `layout_override` parse as `"inherit"`, `"disabled"`, and `{ index = N }`; omitted values default correctly and invalid values fail.
- [x] A configured override is sent after binding creation and before enabling, for every seat, inside the manage setup phase.
- [x] A global override applies by default; `disabled` suppresses it for that binding; `index` overrides it.
- [x] Reload destroys/recreates the list and reapplies the override; removing it leaves no stale pin, and a parse failure keeps the running configuration.
- [x] Transient seats inherit the same configuration; an out-of-range index is accepted and documented rather than client-validated.
- [x] No duplicate-key validation is added; first matching binding remains the rule.
