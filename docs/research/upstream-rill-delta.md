<!--
SPDX-FileCopyrightText: © 2026 Julian Andrews
SPDX-License-Identifier: AGPL-3.0-or-later
-->

# Upstream rill 0.7.0..HEAD: what is worth porting to tailrace

All evidence is read from the two git trees: upstream `lzj15/rill` (`/tmp/rill-clone`, HEAD `2b92ccb`) and tailrace (`4653802`). No blogs, no secondary summaries. Upstream `src/…:line` references are counted on the HEAD tree; every commit short-SHA maps to a full Codeberg URL in "Sources" at the end. No production build or full test suite was run. One runtime observation (a temporary harness test, §6) is marked inline; all other runtime claims are static-reading claims.

## Baseline assumption

tailrace records no upstream commit it was ported from; its initial commit is **2026-08-30**, before upstream tag `0.7.0` (2026-09-15). The delta treated here is therefore **0.7.0..HEAD**, with the 16 commits after `0.7.1` (2026-11-25) marked as the 0.8.0-dev core. At `0.7.0` upstream had exactly tailrace's shape: one flat `window_list` per workspace, horizontal-only scrolling, per-window `proportion`, `horizontal_gap`/`vertical_gap` (`0.7.0:src/layout.zig`, `0.7.0:src/types.zig`). **[INFERENCE]** tailrace descends from that model (directly or through rill-ed), so 0.7.0 is the correct conceptual baseline even though no SHA is recorded. Two older features that predate 0.7.0 but were never ported are covered separately in §10 after `git merge-base --is-ancestor` confirmed both are in `0.7.0`.

## Summary

| Change | Upstream commit | tailrace today | Verdict | Effort / risk |
|---|---|---|---|---|
| Vertical scrolling mode, `AxisRect`, per-output `direction` | `6a4cbfc` | Horizontal only; no `Output.direction` (`src/types.rs:205-216`) | NOT PORTED; product decision; adopt only as a scoped project | L / medium |
| Stacking (`Stack`, per-stack proportion, in-stack split) | `3f70590`, `7f6412a` | Flat window list; proportion and maximize are per window (`src/types.rs:63-73,155-157`) | PRODUCT DECISION / not ported | XL / high |
| Per-window rules | `8a75f20`, docs `0a1b5fc`/`f8e3ea9` | Richer rule engine; missing `open_fullscreen`/`open_maximized` | ALREADY EQUIVALENT/BETTER; optional 2-field port | S / low |
| `validate <PATH>` subcommand | `0142c27` | `-c <path> --check-config`, plus semantic checks | ALREADY EQUIVALENT/BETTER | — |
| Default-config drift test | `c5ad051` | `example_config_parses` (`src/config.rs:284-295`) | ALREADY EQUIVALENT (value equality slightly weaker) | XS |
| `session_unlocked` handling | `dac142c` | Save/restore focus + refocus, keybinding gate | ALREADY STRONGER | — |
| Swap keeps scroll position | `7b3ce20` + `15b7439` | Index swap only; strip re-anchors on focused `current.x` | **WORTH PORTING** (visible bug) | M / low |
| Tiled proportion clamp | `4093b2f` (partial) | Unclamped adjust/set/config/rule/preset; slot can exceed output | **WORTH PORTING** as validation, not as a verbatim fix | S / low |
| Fullscreen request gate | `be6fac7` | Handled unconditionally (`src/window.rs:176-193`) | ALREADY EQUIVALENT | — |
| `pending_windows_list` into WM | `a231160` | `wm.pending_windows` (`src/wm.rs:48`) | ALREADY EQUIVALENT | — |
| Window handler extraction | `2b92ccb` | `window_event` + helpers (`src/window.rs:19,336,357`) | ALREADY EQUIVALENT | — |
| `axis_rect` cached in `Window` | `89bb104` | No axis concept | NOT APPLICABLE unless vertical mode is adopted | — |
| Open-maximized initial rect | `7fbdedb` | No `open_maximized` rule | NO CHANGE NEEDED; stale start_rect never reaches the compositor | — |
| Zig 0.17 / xkbcommon / wayland / protocol builds | `8afe4c4`, `7ad7981`, `262527e`, `27408c7`, `e19d381`, `f425121`, `2fd158b` | Rust deps; protocol XML already byte-identical | NOT APPLICABLE (protocol row already equivalent) | — |
| `SA_NOCLDWAIT` child reaping | `b35a0fd` | Already set (`src/main.rs:160-175`) | ALREADY EQUIVALENT | — |
| Dynamic workspaces (older) | `d462cad` | Fixed `[Workspace; 10]`, named slots | POOR FIT / not ported | XL / high |
| Passthrough (older) | `cfa7cee` | Absent | OPTIONAL PORT | M / low-medium |

## Recommendations, highest value first

1. **Fix swapped-window movement with a per-workspace scroll cursor** (`7b3ce20`, `15b7439`). Add `scrolling_cursor: Option<i32>` to `Workspace` (`src/types.rs:155-174`); set it in the `MoveWindowLeft`/`MoveWindowRight` arms immediately before the swap (`src/keybinding/dispatch.rs:342-356`) to the displaced window's old main coordinate, exactly as `movement.sendStack` does upstream (`src/movement.zig:92-99`). Resolve it in `layout::update`/`scroller::apply` instead of `windows[focused].current.x` (`src/layout/scroller.rs:258-262`) and **take** it (clear) on every pass, including the no-focus early return — upstream's `arrangeScrolling` returns before clearing (`src/layout.zig:144-148`), which is the stale-state bug to avoid. Tests: two unequal-width windows, move right, assert the moved window lands at the neighbour's old right edge and the neighbour moves left; same to the left; a blocked move leaves geometry untouched.
2. **Validate/clamp tiled proportions at every entry point** (the lesson of `4093b2f`, which is only a partial fix). Reject `default_window_width`, `window_rules[].default_window_width` and `preset_column_widths` proportions outside `(0, 1]` in `config::parse` (`src/config.rs:35-108`); clamp in the single consumer `scroller::width_with_gap` (`src/layout/scroller.rs:230-245`) as a safety net; and apply `(proportion + increment).min(1.0)` in `AdjustWindowWidth` (`src/keybinding/dispatch.rs:172-199`). Upstream is not a template here: its clamped field is dead (see §7), and the live stack value from a rule is unclamped, so a rule of `2.0` still overflows.
3. **Complete the rule action set** with `open_fullscreen` and `open_maximized` (`8a75f20`). Both are small additions to `WindowRule` (`src/types.rs:320-335`) and `add_window` (`src/window.rs:357-444`): `open_fullscreen` sets `geom.is_fullscreen`; `open_maximized` sets `proportion = 1.0` (the tailrace analogue of upstream `stack.is_maximized`; `is_maximized_to_edges` is a different, niri-style behaviour and would be wrong here). **Do not change the initial rectangle:** pending windows are initialized with `propose_dimensions(0,0)` + `hide` (`src/layout/mod.rs:114-130`), `add_window` does no protocol I/O, and the first `place_window` runs from `snap_to_finish` after `geom.current = finish` (`src/layout/mod.rs:363-371`); the stale `start_rect` width is never sent, so `7fbdedb` has no tailrace gap. Tests: a rule that opens fullscreen/full-width, and that `open_maximized` survives a later unmaximize.

Ranked below these, because they are product decisions rather than fixes: vertical scrolling (§1) and stacking (§2). Passthrough (§10) is a reasonable optional feature but is outside the 0.7.0..HEAD delta.

## 1. Vertical scrolling mode — `6a4cbfc`

**Upstream.** `AxisDirection` plus `AxisRect { main, cross, main_size, cross_size }` with `fromRect`/`toRect` ([`src/types.zig:123-164`](https://codeberg.org/lzj15/rill/src/commit/2b92ccb343c48e5466a09c4bcee699afeb29ddb9/src/types.zig#L123)); every output stores `direction` (`src/types.zig:65`, defaulted on add at `src/output.zig:20,41`); layout computes in main/cross (`src/layout.zig:138-170`); `movement.getTarget` maps a physical `Direction` to a stack or workspace according to the axis (`src/movement.zig:10-63`); the ~40 direction-specific actions collapse to `focus`/`move_stack`/`send_stack`/`focus_output`/… carrying `Direction` (`src/types.zig:266-304`); gaps become axis-neutral `{ in_stack, scrolling, margin }` (`src/types.zig:206-210`); `toggle_output_direction` flips per output (`src/keybinding.zig:104-109`). Docs: `docs/Layout.md:38-48`.

**tailrace today.** Horizontal-only, and the axis is baked into the pipeline:

- `src/layout/scroller.rs:23-185` — all arithmetic is `x`/`width`; `snap_to_edge` (`:301-339`) is x-only.
- `src/layout/mod.rs:49-50` — workspaces are stacked with `y_offset = offset * output.rectangle.height`.
- `src/layout/common.rs:19-30` — new tiled windows start past the right edge.
- `src/keybinding/dispatch.rs:277-600` — explicit `FocusWindowLeft`, `FocusWorkspaceAbove`, `FocusOutputLeft`, `MoveWindowToOutputAbove`, etc., not an axis-mapped direction.
- `src/indicator.rs:375-392,404-435` — the overflow card is explicitly a horizontal track keyed on `output_width`.
- `src/types.rs:421-449` — `horizontal_gap`/`vertical_gap` encode the axis in their names.
- `src/types.rs:205-216` — no `direction` on `Output`; there is also no `ToggleOutputDirection` action in `src/actions.rs:41-111`.
- Overview (`src/overview.rs:62-110`), focus/borders (`src/layout/focus.rs`), output identity (`src/layout/migrate.rs`) and the pointer clamps (`src/seat.rs`) are axis-neutral.

**Verdict: PRODUCT DECISION, not a mechanical port.** `AxisRect` is a genuinely clean seam: the scroller can be parameterised by an `Axis` and keep its current body, and the directional-action rewrite is what makes the rest of the WM axis-agnostic. Costs are real: a breaking config rename (or accepting ambiguous `horizontal_gap` names), a vertical indicator presentation or none, and duplicated tests for the vertical axis. Effort L, risk medium. Worth a design spike only if rotated/vertical output users exist; do not do it as a mechanical port.

**tailrace-specific consequence (not an upstream port).** `ContentBounds` carries only `min_width`/`max_width` (`src/types.rs:36-42`), and `width_with_gap` uses them to clamp the **scroll-axis** column width (`src/layout/scroller.rs:230-245`). In a vertical layout the scroll axis is height and the cross axis is width; a horizontal band's width is the full output width, so the current clamp target disappears — a band narrower than the output would need centering/limiting, or the constraint would have to move inside the stack, or the client's width minimum would be violated. `preset_column_widths`, `default_window_width`, `AdjustWindowWidth` and `ExpandColumnToAvailableWidth` likewise have width-named math that assumes width == scroll axis. Upstream has no bounds feature, so this is tailrace design work to decide together with the axis change, not something to copy.

Gotchas: `Output.direction` is reset to `.horizontal` when an output is re-added upstream (`src/output.zig:20,41`), so a hotplug loses the user's choice; tailrace's `DetachedOutput` restore path (`src/layout/migrate.rs`) should carry it if this is built. The indicator's `build_plan` signature takes a width and x-rects; generalising it, not rotating the drawing, is the cleaner cut.

## 2. Stacking — `3f70590` + keybindings `7f6412a`

**Upstream.** A workspace becomes `stack_list: ArrayList(Stack)` (`src/types.zig:68-80`); `Stack = { window_list, focused_window_idx, proportion, is_maximized }` (`src/types.zig:82-87`); `Window.proportion` survives but is unused by layout (default `1.0`, `src/types.zig:89-100`). `arrangeStacks` places the focused stack at the scroll cursor, then splits each stack's **cross axis equally**: `window_size = (cross_size - (n-1)*in_stack_gap) / n`, with no individual proportion inside a stack (`src/layout.zig:306-327`). Stack proportion is along the scroll axis only. New actions `move_window_between_stacks`, `focus_window_in_stack`, `move_window_in_stack` (`src/types.zig:286-309`) are the cross-axis operations, with the list surgery in `src/movement.zig:151-286`; `center_focused_window` becomes `center_focused_stack` (`src/types.zig:194-195`).

**tailrace today.** The flat list and per-window proportion are the model, not an omission: `WindowGeom.proportion` (`src/types.rs:64-73`), `Workspace.window_list` (`src/types.rs:155-157`), and features built on the per-window slot — preset widths, `ExpandColumnToAvailableWidth`, `CenterColumn`, `is_maximized_to_edges`, `min_width`/`max_width` bounds (`src/layout/scroller.rs:230-245`, `src/keybinding/dispatch.rs:137-216,743-786`), per-window overflow centering and latches (`src/layout/mod.rs:71-103`).

**Verdict: PRODUCT DECISION, not a port.** Upstream's split is equal by construction, so adopting it means *losing* whatever per-window widths a stack holds; the missing cross-axis operations would also have to be designed as new tailrace actions, not mapped onto existing ones. Adopting upstream's `Stack` would move proportion from `WindowGeom` to `Stack` and change:

- focus state from one index to `(stack_idx, window_idx)`; every consumer in `src/wm.rs:139-183,248-305`, `src/layout/focus.rs`, `src/layout/migrate.rs`, `src/window.rs:220-444`, `src/output.rs:48`;
- MRU and ctl: MRU is keyed by window identifier (`src/wm.rs:224-246`), `ctl windows` prints one row per window with a `focused` flag determined by `(workspace, window_idx)` (`src/ctl.rs:207-245`); both would need stack-aware focus;
- overview, which enumerates windows across all workspaces (`src/overview.rs:62-110`);
- sticky pull (`src/wm.rs:248-305`), which moves individual windows between workspaces; a sticky window inside a stack forces a decision — pull the whole stack or detach just the window — and no upstream behaviour defines it;
- window rules: `default_window_width` would size a stack, not a window, so a rule cannot target an already-open stack;
- maximize: `is_maximized_to_edges` fills the whole workspace rect without moving the slot, which is coherent only when the window owns a column; inside a multi-window stack it would cover its siblings and the neighbouring stacks. Upstream correspondingly moved `is_maximized` to `Stack` (`src/types.zig:82-87`), so a port has to replace this per-window feature, not preserve it.

Effort XL, high regression risk across the hotplug suite. Upstream is a fair reference for the list surgery in `movement.zig`, but the per-window features have no stack analogue. Do not schedule this without an explicit product decision to give up per-window widths.

## 3. Per-window rules — `8a75f20` (docs `0a1b5fc`, `f8e3ea9`)

Upstream: `getRuleActions` returns the **whole action set of the first matching rule** (`src/window.zig:159-179`); `match.app_id` is exact, `match.title` uses `std.mem.indexOf` (substring); four actions `open_in_workspace`, `open_with_proportion`, `open_fullscreen`, `open_maximized` (`src/types.zig:243-258`, `src/window.zig:181-204`). tailrace: per-field first-match, `floating` any-match, glob `title`, `open_on_output` with focused-output fallback, `min_width`/`max_width`, named workspaces (`src/types.rs:315-375`, `src/window.rs:357-444`, validation in `src/config.rs:35-108`). This is a deliberate semantic divergence, **not a defect to fix**: per-field merging lets one rule float a dialog while another sets its width, and glob titles are what users actually match. `f8e3ea9`'s Window-Rules page documents upstream's semantics only; tailrace's README/config example already describe its own.

Only the two missing actions are worth adding (Recommendation 3). Do **not** copy `7fbdedb`'s initial-rect change: the probe in Recommendation 3 shows tailrace's stale `start_rect` is never sent, because the window is hidden until `snap_to_finish` places it from `finish`.

## 4. Config validation — `0142c27`, `c5ad051`

Upstream adds `rill validate <PATH>`, which reuses the parser and reports `Invalid config: <path>: <errorName>` (`src/main.zig:23-74`, `src/config.zig:28-35`); the parser itself performs no semantic checks. tailrace has `-c/--config <path> --check-config` (`src/main.rs:32-54,144-159`) and, before returning, checks rule workspace ranges, duplicate/declared workspace names, rule/binding references, contradictory min/max widths, and rejects unknown keys (`src/config.rs:35-108`; tests `:204-282`). Errors are toml errors that name the line. **ALREADY EQUIVALENT/BETTER**: same UX shape (parse, print, exit non-zero), more checks, and `--check-config` composes with `-c` instead of requiring a second command form.

`c5ad051` adds a Zig build test that every field of `config.zon` equals `types.Config{}`. tailrace's `example_config_parses` (`src/config.rs:284-295`) parses `config.example.toml` but only asserts that the binding lists equal the built-in defaults. A cheap strengthening (XS) is to compare the example's non-commented scalar values against `Config::default()`, which catches the drift class `c5ad051` targets. No port needed.

## 5. Session lock — `dac142c`

Upstream's entire fix is one line: `.session_unlocked => wm.task = .layout` (`src/main.zig:215`). tailrace already saves the focused window on `SessionLocked`, restores it (or drops it if the window closed), clears every seat's stale focus cache, sets `needs_refocus` and requests a manage pass on unlock (`src/app.rs:254-281`); it suppresses focus commands while locked (`src/layout/focus.rs:80-83`) and keybindings too (`src/keybinding.rs:131-134`). The harness proves no focus requests are sent while locked and exactly one refocus after unlock (`src/hotplug/manage.rs:128-147`). **ALREADY STRONGER**; nothing to take.

## 6. Window movement with swapping — `7b3ce20` (+ prerequisite `15b7439`)

**Upstream bug and fix.** Swapping two windows changes their order but not their `current_rect`; the next layout re-derives the strip origin from the focused window's old position, so the move is visually lost. `7b3ce20` sets `workspace.scrolling_cursor` *before* the swap: `left_window.current_rect.x` when moving left, and `right.current.x + right.width - window.width` when moving right (the commit's `src/keybinding.zig`; after stacking the same idea survives in `movement.sendStack`, `src/movement.zig:92-99`). `15b7439` introduced the cursor so layout consumes it instead of the focused window's rect (`src/layout.zig:150-151`) and clears it after (`src/layout.zig:169`).

**tailrace.** `A::MoveWindowLeft | A::MoveWindowRight` only swaps list entries and the focus index (`src/keybinding/dispatch.rs:342-356`); there is no cursor field on `Workspace` (`src/types.rs:155-174`); `scroller::apply` anchors on `windows[focused].current.x` (`src/layout/scroller.rs:258-262`, no-focus branch `:126-137`). **Verified with a temporary harness test** (four 0.5-wide tiled windows on a 1920 output, focus index 2, `MoveWindowLeft`): before `A x=-1900, B x=-945, C x=10, D x=965`; after `A x=-945, C x=10, B x=965, D x=1920`. The moved window `C` did not move at all, `B` jumped right into the slot beyond it, and `D` was pushed to the right edge (entirely off-screen). `snap_to_edge` cannot repair it because the tail (`D`) is already at/over the right edge, so `tail_distance` is `None` (`src/layout/scroller.rs:323-325`). The same lost-move state is visible whenever a window remains to the right of the swap target; with only two windows, or with the target at the strip end, `snap_to_edge` happens to re-align the strip and hides it.

**WORTH PORTING.** It is a self-contained state addition plus a two-line change in each swap arm, and it fixes the `…OrToOutput…` redirection paths for free (they delegate to these arms, `src/keybinding/dispatch.rs:390-420`). Risk: a stale cursor must never survive a pass — clear it for the 0x0-output early continue (`src/layout/mod.rs:45-47`) and the overview early return (`:30-34`) too, not only in the normal loop.

## 7. Tiled proportion clamp — `4093b2f` is partial

Upstream's commit clamps the value an action writes (`@min(1.0, …)` at `src/keybinding.zig:129`) and rejects `set_stack_proportion > 1.0` (`:131-133`), and it clamps `window.proportion` (`src/window.zig:225`). That last clamp is **dead**: a grep for `.proportion` over `src/*.zig` shows `Window.proportion` is only ever assigned there and never read; layout and movement read `Stack.proportion` (`src/layout.zig:264,296`, `src/keybinding.zig:116`, `src/movement.zig:228`). The live value is the stack's, assigned unclamped from the config default or a rule (`src/window.zig:190,201,235-238`); `open_maximized` only substitutes `1.0` for the **initial rect** (`src/window.zig:213`), not for `Stack.proportion`. So a rule `open_with_proportion = 2.0` still produces an oversized stack upstream (direct reading, not inference). The commit is a partial fix, not a closed class.

tailrace's gap is broader because every width path is unclamped:

- `AdjustWindowWidth` checks only the minimum and adds without an upper bound (`src/keybinding/dispatch.rs:172-199`, assignment at `:196`).
- `SetWindowWidth` assigns any tiled value (`:200-216`, assignment at `:215`; `SetWindowWidth(0.0)` or `2.0` both accepted).
- `default_window_width` and `window_rules[].default_window_width` reach `WindowGeom::new` unvalidated (`src/window.rs:395-398`; `src/config.rs:35-108` has no range check).
- `cycle_preset_width` converts a `Fixed` preset to `px / base_width`, which can exceed 1.0 (`src/keybinding/dispatch.rs:743-786`).
- `scroller::width_with_gap` multiplies that value by the available width with no clamp (`src/layout/scroller.rs:230-234`), and `focused_window_layout` cannot fix an over-wide slot: it clamps `x` but not `width` (`:269-270`).

**Recommendation: own the fix rather than porting `4093b2f`.** Validate configured values loudly at parse time (`(0, 1]` for every config/rule/preset proportion) and clamp in `width_with_gap` (the only consumer, shared with `overflows`), so no path — rule, preset, or future action — can overflow. Tests: `AdjustWindowWidth` repeated past 1.0 yields the maximum slot; a rule or top-level width of `2.0` is a parse error; a `Fixed(4000)` preset on a 1920 output caps at the available width.

## 8. Fullscreen and the remaining architecture refactors

- `be6fac7` removed the `wm.task != .none` gate so a fullscreen request is never dropped mid-manage. tailrace handles `FullscreenRequested`/`ExitFullscreenRequested` unconditionally (`src/window.rs:176-193`), and only the *focused* fullscreen window is handed to the compositor (`src/layout/mod.rs:342-383`) with the rest informed; **ALREADY EQUIVALENT**, and the focused-only handoff is a deliberate, better-scoped divergence.
- `a231160` moved the pending list into the WM; tailrace has `wm.pending_windows: Vec<PendingWindow>` (`src/wm.rs:48`) and no module-level state. **ALREADY EQUIVALENT.**
- `2b92ccb` extracts `handleWindowEvent`/`handlePendingWindowEvent` from the listener. tailrace's `window_event` already delegates to `set_pending_string` and `add_window` and returns a `needs_manage` bool (`src/window.rs:19,336,357`); **ALREADY EQUIVALENT** in shape, arguably cleaner because the caller decides whether to request a manage pass.
- `89bb104` caches an `AxisRect` on each window to avoid repeated rect/axis conversion in `arrangeStacks`, and moves the fullscreen target assignment into `apply` (`src/layout.zig:59-66,161-167`). With one axis and one conversion per window there is nothing to cache; **NOT APPLICABLE** unless vertical mode (§1) lands, at which point the cache becomes worthwhile.
- `bccf839` (`finish_rect`→`target_rect`) and `cfacf32` (style) have no tailrace action; tailrace already uses `finish`/`snap_to_finish`.
- `b35a0fd` sets `SA_NOCLDWAIT` instead of waiting on spawned children. tailrace already does this, with `SA_RESTART` and a comment explaining why `SIG_IGN` would break child `waitpid` (`src/main.rs:160-175`); spawning is a double-fork `setsid` in `src/spawn.rs:10-60`. **ALREADY EQUIVALENT.**

## 9. Build and dependency commits

`8afe4c4` (Zig 0.17), `a9d0826`/`c7ae847` (build names/gitignore), `e19d381`/`f425121`/`2fd158b` (vendored/lazy wayland), `7ad7981`/`262527e` (drop system xkbcommon and vendor `xkbcommon-keysyms.h`) are Zig-toolchain work with no Rust analogue. tailrace intentionally depends on the `xkbcommon` crate (`Cargo.toml:22`) and resolves key names through `xkb::keysym_from_name` (`src/keybinding.rs:58-64`), which is the same data source upstream now vendors. **NOT APPLICABLE.**

`27408c7` moved the river protocol XML out of the Zig build into `protocol/`. tailrace already vendors the three XMLs, generates them in `build.rs`, and pins the source revision (`protocol/README.md`). A byte-wise `diff` of the two trees' `river-window-management-v1.xml`, `river-xkb-bindings-v1.xml` and `river-layer-shell-v1.xml` showed **no differences**; both are `river_window_manager_v1` v6. **ALREADY EQUIVALENT.**

## 10. Older upstream features never ported

Both are ancestors of `0.7.0` (verified with `git merge-base --is-ancestor`), hence outside the strict delta but relevant to the "what does upstream have that tailrace does not" question.

**Dynamic workspaces (`d462cad`).** Upstream removes un-focused empty workspaces during layout and always appends one empty workspace (`src/layout.zig:114-136`); keybinding bounds became `workspace_list.items.len`. tailrace has a fixed `[Workspace; 10]` (`src/types.rs:210`), 1-based workspace numbers throughout config and validation (`src/config.rs:37-77`), named workspaces pinned to a slot (`src/types.rs:345-355`), and fixed-array assumptions in overview, ctl labels, migrate/detach and the test harness. **Poor fit / deliberate divergence:** dynamic renumbering would invalidate named slots and every "workspace N" reference; porting means converting `[Workspace; 10]` to a `Vec`, giving names stable identity, and redesigning the config model — XL, high risk. Not recommended.

**Passthrough (`cfa7cee`).** Upstream keeps one global `is_passthrough` (`src/types.zig:33`). The original commit gated each event; at HEAD the manage task instead disables every xkb and pointer binding except `toggle_passthrough` while it is on (`src/main.zig:282-299`), and the pointer listener early-returns as a second guard (`src/seat.zig:136`). tailrace has no equivalent (no `passthrough` symbol anywhere in `src/`). It is implementable per seat, which is better for tailrace's multi-seat model: store the flag on `SeatState` (`src/app.rs:47-62`), add the action to `KeybindingAction`, and on toggle disable every `xkb_bindings`/`pointer_bindings` entry on that seat except the toggle, re-applying the state after `setup_keybindings` rebuilds the lists (`src/keybinding.rs:67-110`). Medium effort, low-medium risk; worth doing only if games/VM/remote-desktop users ask.

## Design comparisons where both trees solve the same problem

- **Window rules:** tailrace wins. Per-field first-match, glob titles, output targeting with fallback, width bounds and parse-time validation are a superset of upstream's whole-rule first-match, substring title and four actions. Adopt only the two missing action fields.
- **Config validation UX:** tailrace wins. `--check-config` is composable with `-c` and checks semantics; upstream's `validate` is a separate command that only parses.
- **Scrolling axis:** upstream's `AxisRect`/`Direction` is the better *design* for two axes; tailrace's x-only code is the better *fit* for one axis because it is simpler. Adopt the seam only together with vertical mode.
- **Maximize/fullscreen:** upstream's maximize is "proportion 1.0 on the stack" and its fullscreen is a per-window bool; tailrace separates `ToggleMaximizeColumn` (width 1.0), `is_maximized_to_edges` (cover the workspace without widening the slot) and compositor-owned focused fullscreen (`src/layout/mod.rs:342-383`). tailrace's split is more expressive; keep it, and map any new rule field onto these semantics explicitly.
- **Session lock:** tailrace wins decisively (focus save/restore, cache invalidation, refocus retry) over a one-line task assignment.

## Sources and limits

Every upstream file reference in this note resolves against one of these commit trees; append `src/<file>` to a URL, or open the commit page, to reach the cited lines.

| Short | Subject | Codeberg tree URL |
|---|---|---|
| `2b92ccb` (HEAD) | handler extraction; current tree | <https://codeberg.org/lzj15/rill/src/commit/2b92ccb343c48e5466a09c4bcee699afeb29ddb9/> |
| `6a4cbfc` | vertical scrolling | <https://codeberg.org/lzj15/rill/src/commit/6a4cbfc615bb4492c71d5221334ae745fc7665be/> |
| `3f70590` | stacking | <https://codeberg.org/lzj15/rill/src/commit/3f705905e6bc3837b3e07a3dabc0ee112c6e0673/> |
| `7f6412a` | stacked-window keybindings | <https://codeberg.org/lzj15/rill/src/commit/7f6412a0220cfaf8c723ab1a5c2c5dbbc5d4fd64/> |
| `8a75f20` | per-window rules | <https://codeberg.org/lzj15/rill/src/commit/8a75f20d3f5d4e466d8812db28bed020aa710eac/> |
| `0a1b5fc` | docs: README split | <https://codeberg.org/lzj15/rill/src/commit/0a1b5fc6a8212f5062ab169f491d9f7155e85804/> |
| `f8e3ea9` | docs: improve project docs | <https://codeberg.org/lzj15/rill/src/commit/f8e3ea9fde0bdbae5143c16873e6379a467ab996/> |
| `0142c27` | `validate` subcommand | <https://codeberg.org/lzj15/rill/src/commit/0142c270e2754745d67e00a5ad045a33e3f28293/> |
| `c5ad051` | default-config test | <https://codeberg.org/lzj15/rill/src/commit/c5ad0512fe9229e984debec4f7b6b6bf6d98a2b7/> |
| `dac142c` | session unlock | <https://codeberg.org/lzj15/rill/src/commit/dac142c845b17bd0b78621b75e38c80b786e0900/> |
| `7b3ce20` | swap scroll cursor | <https://codeberg.org/lzj15/rill/src/commit/7b3ce20659218c86cf25ff66a2e600af03b33cf7/> |
| `15b7439` | `scrolling_cursor` refactor | <https://codeberg.org/lzj15/rill/src/commit/15b7439646aa04b674a6d9415010a50dc4e6e8f0/> |
| `4093b2f` | proportion clamp (partial) | <https://codeberg.org/lzj15/rill/src/commit/4093b2f1461aedc5e9c0f704bde4bf982066ed0a/> |
| `7fbdedb` | open-maximized rect | <https://codeberg.org/lzj15/rill/src/commit/7fbdedb8725089ca9fe24f557b72bdf467166711/> |
| `be6fac7` | fullscreen gate | <https://codeberg.org/lzj15/rill/src/commit/be6fac7ed43a01663aab991666d980a912b50bf5/> |
| `a231160` | pending list into WM | <https://codeberg.org/lzj15/rill/src/commit/a23116015c5540bb2e40631d7581dfa9b50467e9/> |
| `89bb104` | `axis_rect` in window | <https://codeberg.org/lzj15/rill/src/commit/89bb10457862c0a2999d663f9655cc12cfbcf586/> |
| `bccf839` | `finish_rect`→`target_rect` | <https://codeberg.org/lzj15/rill/src/commit/bccf839973561231003910df35ae922477752c4f/> |
| `cfacf32` | keybinding style | <https://codeberg.org/lzj15/rill/src/commit/cfacf329fa6d4a7a6b72ef3fcccac3dd6fc73ab7/> |
| `b35a0fd` | `SA_NOCLDWAIT` | <https://codeberg.org/lzj15/rill/src/commit/b35a0fd022e015f0c3e43f892555d73e0643bcfa/> |
| `8afe4c4` | Zig 0.17 | <https://codeberg.org/lzj15/rill/src/commit/8afe4c4198389bc2d3b68a2d01930445bb96af55/> |
| `7ad7981` | drop system xkbcommon | <https://codeberg.org/lzj15/rill/src/commit/7ad79815df3ed83b9124b2c6fd2dfe4e64853db9/> |
| `262527e` | vendored keysyms header | <https://codeberg.org/lzj15/rill/src/commit/262527e7042f765c83d734bffc3bd5eec904a244/> |
| `27408c7` | protocol XML vendored | <https://codeberg.org/lzj15/rill/src/commit/27408c7acec1ce9306b52948a72886b8862e3a2b/> |
| `e19d381` | vendored wayland | <https://codeberg.org/lzj15/rill/src/commit/e19d3810922b95a298d6318ce25dc6c4b9409db8/> |
| `f425121` | lazy wayland dependency | <https://codeberg.org/lzj15/rill/src/commit/f425121b9b33f96f0eab1bda60e9cb8076eb0637/> |
| `2fd158b` | build hash fix | <https://codeberg.org/lzj15/rill/src/commit/2fd158b60e143eb8c62c0e4dea9cb783ecf4dd9b/> |
| `a9d0826` | build names | <https://codeberg.org/lzj15/rill/src/commit/a9d08269b092e87ec8cf02d923fc3c459d8457d1/> |
| `c7ae847` | gitignore | <https://codeberg.org/lzj15/rill/src/commit/c7ae847da421e6d3a910f9c249fd4ce048d0b6e4/> |
| `d462cad` (pre-0.7.0) | dynamic workspaces | <https://codeberg.org/lzj15/rill/src/commit/d462cad84f9081f97aaae1297d8fc6e541d89a36/> |
| `cfa7cee` (pre-0.7.0) | passthrough | <https://codeberg.org/lzj15/rill/src/commit/cfa7cee6b4967ab9f27b8565212045896c9cf950/> |

Tag `0.7.0` (baseline) is browsable at <https://codeberg.org/lzj15/rill/src/tag/0.7.0/>; `git merge-base --is-ancestor` confirmed `d462cad` and `cfa7cee` are in it.

- Delta `0.7.0..HEAD` was read with `git log --stat` and `git show` for every commit named above, plus `src/*.zig`, `config.zon`, `docs/*.md` and `protocol/` at HEAD.
- tailrace tree at `4653802` (2026-12-01); claims cite `src/…` + counted line ranges. Protocol equality: `diff` of all three XML files between `/tmp/rill-clone/protocol/` and `tailrace/protocol/` returned no differences.
- **Baseline uncertainty:** tailrace's provenance SHA is unrecorded; the 0.7.0 structural match is strong evidence but an inference. If tailrace was ported from a later 0.7.x snapshot, rows marked "ALREADY EQUIVALENT" still hold because the cited tailrace code is the evidence, not the upstream tag.
- Static-reading limits: one runtime observation was made by the parent with a temporary harness test (the four-window `MoveWindowLeft` sequence in §6, then deleted; no other build/test was run). All other claims are static-reading claims. The upstream rule→stack overflow is a direct reading (the clamped `Window.proportion` is assigned and never read), but no run confirms the resulting geometry. Both should be pinned by a test before and after any port.
- Not examined in depth: `src/animation.zig` (no animations in tailrace by design), upstream `src/seat.zig` multi-seat differences (tailrace is structurally ahead), and the pre-0.7.0 history other than the two named features.
