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

---

# Second delta: `2b92ccb..2c973a6` (0.8.0 shipped, 0.8.1-dev)

Evidence: upstream `lzj15/rill` at `2c973a6` (2026-12-07, `git describe` = `0.8.0-7-g2c973a6`) and tailrace at `3ecb109` (2026-12-08). Line numbers are counted on those two trees; every upstream `src/…`/`protocol/…` reference resolves in the "Sources: `2b92ccb..2c973a6`" table at the end. Everything below is a static-reading claim; no build or test was run. The `0.7.0..2b92ccb` evidence and its source table above are unchanged.

## Release context

| Ref | Commit | Meaning for this delta |
|---|---|---|
| `0.8.0` | `d45feef` | `git tag --contains 2b92ccb` → `0.8.0`, so the previous survey's HEAD *is* the 0.8.0 baseline. `2b92ccb..0.8.0` is 5 commits (`31eb655`, `a929b3f`, `e8cc9b6`, `ca8275d`, `d45feef`): all shipped. |
| `0.8.1-dev` | `c8c195e` | Version bump immediately after the release; `a159286` is its parent. Everything from `a159286` on is unreleased at `2c973a6`. |
| HEAD | `2c973a6` | `0.8.0..HEAD` is 7 commits. |

So the delta is half shipped 0.8.0 content (content clipping, stack-movement reorganisation, seat-handler extraction, README) and half unreleased 0.8.1-dev work (`layout_override`, deinit, naming, generated versions, both workspace-protocol commits). None of it revisits the 0.8.0 feature set the previous survey analysed (vertical scrolling, stacking, dynamic workspaces), which predates `2b92ccb`.

River-side context, independent of rill's commits: tailrace pins river `main` `fd5ea7f`, where the newest window-management protocol is v6 (`protocol/README.md:13-20`). River `main` at `dba7e0e` now ships `protocol/river-workspace-v1.xml` and advertises `river_window_manager_v1` v7; v7 adds exactly one request, `river_seat_v1.notify_next_keyboard_input`, for "hide cursor when typing" (river `4c6595a`). tailrace binds v6 explicitly (`src/app.rs:158-165`) and a v7 server accepts that, so v7 forces no work, but the pin must be refreshed before any of §A. rill's copy of the workspace XML is byte-identical to river `dba7e0e`'s (verified by `diff`), including the `f2be3c4` attribute-name fix, so it can be vendored verbatim.

## Summary

| Commit | Change | tailrace today | Verdict | Effort/risk |
|---|---|---|---|---|
| `2c973a6` | implements `river-workspace-v1`: one group per output, one workspace per slot, `active` state, `activate_requested` | no protocol support, no workspace export; all state already exists internally | **adopt candidate**, with product decisions inside | M / medium |
| `dc382cc` | vendors the XML and generates the interface | absent | **not applicable** alone; prerequisite of `2c973a6` | XS |
| `a159286` | global and per-binding `layout_override` | request never used; no config field | **adopt candidate** | S / low |
| `e8cc9b6` | content clip box; clip-box branch dedup; `[0,1]` proportion clamp; `2·border` slot floor; floating-resize minimum | no content clip; clip arithmetic already correct (keep it); clamps already equivalent; resize minimum gap | **adopt candidate** (clip box, resize minimum), **not applicable** (branch dedup), **already equivalent** (proportions) | S / low |
| `31eb655` | reorganises stack movement functions, deinits the emptied stack, moves guards to callers | no stacks | **not applicable**; the §2 stacking verdict stands unchanged | — |
| `a929b3f` | extracts `pointerAction` and `focusInteractedWindow` from the seat listener | already factored the same way | **already equivalent** | — |
| `4afbf96` | abbreviates locals **and** moves `@min(1.0, …)` from the dead `Window.proportion` to the live `Stack.proportion` | every width entry point already validates or clamps | **already equivalent** (behaviour); naming N/A (Rust) | — |
| `04885cb` | `deinit()` chains; destroys protocol objects when state is removed | RAII; explicit destroys already present | **not applicable** | — |
| `c4a098e` | binds globals at `generated_version`; checks `roundtrip()` | protocol versions duplicated as literals in `src/app.rs` | **adopt candidate** (XS, optional) | XS |
| `ca8275d` | README | — | **not applicable** | — |
| `d45feef` | release 0.8.0 | — | **not applicable** (release context) | — |
| `c8c195e` | bump to 0.8.1-dev | — | **not applicable** (release context) | — |

## A. `river-workspace-v1` — `dc382cc` + `2c973a6`

### A.1 What the protocol is

`protocol/river-workspace-v1.xml` (338 lines) is the window manager side of `ext-workspace-v1`: the WM creates groups and workspaces and the compositor mirrors them to ext-workspace clients, and ext-workspace requests come back as WM events (`:27-31`). Three interfaces:

- `river_workspace_manager_v1` v1, one request: `create_workspace_group` (`:36-65`, request at `:52`).
- `river_workspace_group_v1` v1: `set_capabilities`, `output_add`, `output_remove`, `create_workspace` (optional identifier, name, capabilities), and the `create_workspace_requested` event (`:67-168`).
- `river_workspace_v1` v1: `assign`, `set_name`, `set_coordinates`, `set_state` (`default`/`active`/`urgent`/`hidden`, `:253-276`), `set_capabilities`, and `activate_`/`deactivate_`/`assign_`/`remove_requested` (`:170-338`).

Every state-changing request is manage-sequence-only (`:58`, `:106`, `:117`, `:128`, `:148`, `:206`, `:217`, `:248`, `:272`, `:293`), i.e. exactly where tailrace's layout pass already runs. A group is either per output or spanning outputs; the protocol names the per-output arrangement as the example (`:71-75`), and that is what rill implements.

### A.2 What rill does

- New module `src/workspace.zig` (146 lines): `arrange` (`:8-73`), `getGroup` (`:75-85`), `getWorkspace` (`:87-123`), `workspaceListener` (`:125-148`). `layout.apply` now takes the whole `*WindowManager` and calls `workspace.arrange` for every output at the top of the pass (`src/layout.zig:23-27`), replacing the old in-layout `handleDynamicWorkspaces` (`2b92ccb:src/layout.zig:114-136`).
- One group per output. A **new** output creates one (`src/output.zig:31-35`) and one workspace per configured slot (`:40-54`), each named `idx+1` with 1-D coordinates `[idx]` (`src/workspace.zig:95-115`). A **reappearing** output reuses the group it still holds (`src/output.zig:23-26`); removal sends `output_remove` (`:113-116`) and keeps the group. The group dies with `Output.deinit` (`src/types.zig:74-77`), each workspace with `Workspace.deinit` (`:93-96`).
- Per pass: `set_state(active = focused)` for every workspace (`src/workspace.zig:44-51`). Fixed workspaces get name and coordinates once, at creation. Dynamic workspaces additionally drop empty unfocused ones (`:13-34`), append a trailing empty one (`:36-41`), and re-send names and coordinates because slot numbers shift (`:56-72`).
- Capabilities: each workspace is created with `.activate` only (`src/workspace.zig:109-113`); the group gets none (`:81`), so an ext-workspace client can switch workspaces and nothing else. `activate_requested` is the sole callback: it focuses that workspace and its output (`:131-147`).
- Graceful degradation: with no `river_workspace_manager_v1` global, `getGroup`/`getWorkspace` return null (`:75-78`, `:87-90`) and `arrange` skips all protocol work (`:45`), which is exactly tailrace's current behaviour.
- Timing wart: `output.add` runs from the `.output` event (`src/main.zig:216-219`), outside a manage sequence, although the XML says these requests may only be made inside one (`:58`). River's handlers do not check the manage state for `create_workspace_group`/`output_add`/`create_workspace` (`river/WorkspaceManager.zig:129-145`, `river/WorkspaceGroup.zig:246-259`), so it works today; a stricter server could reject it. **[INFERENCE]** on server strictness; the request text is explicit. A tailrace port should create and attach in the layout pass rather than in the output event.

### A.3 tailrace today

The state model is already the one rill exports: a fixed `[Workspace; 10]` per output (`src/types.rs:242`), a focused index, named slots (`src/types.rs:380-390`), and `DetachedOutput { workspace_list: [Workspace; 10], .. }` for hotplug (`src/types.rs:250-256`, `src/layout/migrate.rs:67-97`). What is missing is only the **export**: no XML (`protocol/README.md:13-20` lists three), nothing generated (`src/river.rs:40-43`), no proxy fields on `Output`/`Workspace`, no publishing step, and no ext-workspace path. The nearest external view is the read-only ctl row format `output:workspace` (`src/ctl.rs:183-250`).

So the mapping is close to 1:1 with rill's **fixed** mode: one group per output, ten workspaces named by slot, `active` on the focused one. rill's dynamic mode has no tailrace analogue (the fixed 10-slot model is deliberate per the previous survey's §10).

### A.4 Files and tests if adopted

- `protocol/river-workspace-v1.xml` (new, verbatim), the `protocol/README.md` pin table, `build.rs:6-11`, `src/river.rs:10-30` (`generate_interfaces!`) and `:40-43` (`generate_client_code!`).
- `src/app.rs:156-193` (registry arm; bind at version 1, and only use it when bound), plus `Dispatch` impls for the three proxies shaped like `RiverWindowManagerV1` (`src/app.rs:205-292`, whose events are handled by hand; the `delegate_noop!` block at `:292-307` cannot drop `activate_requested`).
- `Output` gains a group handle (`src/types.rs:237-248`), `Workspace` a workspace handle (`:158-180`). Creation belongs in `src/output.rs:33-70`; `output_remove` and destroy belong in the removal branch of `layout::apply` (`src/layout/mod.rs:196-241`, which already destroys the layer-shell output and river output there, and `swap_remove`s the record).
- Re-publication belongs next to the focus/border pass in `layout::apply` (`docs/architecture.md:31-48` describes the manage cycle it must stay inside); `set_name`/`set_coordinates`/`set_state` are cheap and idempotent.
- Hotplug is the real design question: tailrace **drops** the `Output` record on removal (`src/layout/mod.rs:241`) and restores by name into a fresh record (`:253-268`), unlike rill, which keeps the same `Output` struct and re-attaches its surviving group. So a port must either recreate the group and workspaces on restore (simple; ext-workspace clients see the group disappear and reappear) or carry the proxies plus `DetachedOutput` and `assign` them to the new group (stable identity, more state). This is an open question, not a detail.
- Tests: the mini-server is generic — it advertises globals, auto-creates a child object for every `new_id`, and records `(object, opcode, args)` (`src/hotplug/server.rs:24-72`, `:334-341`), so the workspace global costs one `GenericGlobal` and assertions on the create/`set_state`/`set_name`/`set_coordinates` opcodes. Hotplug coverage belongs beside `src/hotplug/outputs.rs:114-231` (detach then re-add); request-shape coverage beside `src/hotplug/keybindings.rs`-style request assertions. A no-global test pins the degradation path.

### A.5 Verdict

**Adopt candidate** for the protocol plumbing, because it exports state tailrace already has and its fixed-slot model matches rill's. Product decisions to make explicitly, not made here: whether to publish workspaces at all; which capabilities to grant (rill grants `activate` only; `assign`/`remove`/`create_workspace` conflict with the fixed 10-slot + named-slot model); what a name is (slot number, `[[workspace]]` name, or both via name + identifier); and whether `activate_requested` should reuse the ctl/keybinding workspace switch. Also an **open question**: group identity across tailrace's detach/restore.

## B. Global and per-binding `layout_override` — `a159286`

**Upstream.** A new `Config.keybindings_layout_override: ?u32` (`src/types.zig:242`) and `Keybinding.layout_override: LayoutOverride` with `.inherit`/`.disabled`/`.index = N` (`:302-312`). `setupKeybindings` applies it to each `river_xkb_binding_v1`: `.inherit` uses the global when set, `.index` overrides, `.disabled` never (`src/keybinding.zig:33-44`), i.e. one `set_layout_override` per binding per seat before `enable()`. Docs in `docs/Config.md` and `docs/Keybindings.md`, sample in `config.zon`.

**tailrace today.** No field and no call: `set_layout_override` appears only as an opcode comment (`src/hotplug.rs:94-95`, "destroy=0, set_layout_override=1, enable=2, disable=3"), and `setup_keybindings` creates bindings with `get_xkb_binding` + `enable` only (`src/keybinding.rs:78-103`). `Keybinding` is `key`/`modifiers`/`action` under `deny_unknown_fields` (`src/types.rs:439-447`), so today the key is a hard config error.

**Fit.** Small and clean. The binding rebuild loop (`src/keybinding.rs:78-103`) already runs per seat and already recreates every proxy, so an override applied there is naturally per-seat and cannot go stale; the rebuild runs inside the manage cycle as `Status::SetupBindings` (`src/app.rs:391-431`), which satisfies the request's manage-sequence requirement (`protocol/river-xkb-bindings-v1.xml:109-124`). The client cannot validate the index — it is a `u32` into the user's xkb layout list, and river stores it unvalidated (`river/XkbBinding.zig:123-126`), so an out-of-range index is a silent no-match rather than an error **[INFERENCE from river storing it as-is]**.

**Files/tests.** `src/types.rs:439-447` (binding field), `:461-500` (`keybindings_layout_override` on `Config`), `src/keybinding.rs:78-103` (apply before `enable`), validation/docs surface in `src/config.rs:110-145`; config-parse coverage beside `src/types.rs:635-680`; request-log coverage beside `src/hotplug/keybindings.rs` (assert opcode 1 and its `u32` argument via `count_requests`/the request log, `src/hotplug/server.rs:334-341`). Nothing else consumes bindings.

**Verdict: adopt candidate** (S, low risk). The only open question is config shape — a flat `keybindings_layout_override` plus a three-case enum, as upstream, versus something narrower.

## C. Content clipping, clip arithmetic, and the proportion floor — `e8cc9b6`

This commit mixes four things; they have different verdicts.

### C.1 Content clip box — adopt candidate

**Upstream.** `placeWindow` now sends `setContentClipBox(0, 0, content_width, content_height)` on every placement, before positioning the node (`src/animation.zig:88-104`), and the pointer-op path does the same and only then disables the output clip (`src/seat.zig:135-176`). It exists because rill animates: `propose_dimensions` is sent each frame, and a client that has not resized yet would paint at its old size, outside the animating slot. The same lag exists in a static layout whenever the proposal changes (new window, focus change) and for the whole duration of an interactive resize.

Why it is safe with borders, precisely: river implements the content clip as `window.box` (the *committed* content size, `river/Window.zig:974-975`) intersected with the requested box (`:1032-1033`), and `drawBorders` then places the frame from that intersection at **0-based** coordinates (`:1040-1078`). With `x = y = 0` the intersection starts at the origin, so the frame stays around the visible slot instead of shifting inward. The upstream protocol text says the same (`protocol/river-window-management-v1.xml:1046-1076`: "borders ... are placed around the intersection of the window content ... and the content clip box"). An **output-edge** clip is still the wrong tool for that reason, which is exactly tailrace's comment (`src/layout/common.rs:259-264`).

**tailrace today.** No content clip anywhere; the opcode is documented and deliberately unused (`src/hotplug.rs:92-95`, `REQ_WIN_SET_CONTENT_CLIP_BOX = 22`, "Must not be used: river positions the border frame at the node origin"). `place_window` proposes dimensions and then clips only borders+decorations to the output (`src/layout/common.rs:209-270`), and `op_action` does the same while disabling the output clip (`src/seat.rs:573-586`). So during a live resize the client's stale, larger content is drawn unclipped inside its slot and can overlap the neighbours; so can a border frame sized to the stale content.

**Fit.** Add the request in `place_window` and `op_action` with `(0, 0, content_w, content_h)`, no separate cache: the box components are exactly the proposed content size already cached in `geom.sent_dimensions` (`src/types.rs:88`), so it must be re-sent whenever that changes, and never for a fullscreen window (the clip is ignored while fullscreen anyway, `protocol/river-window-management-v1.xml:1061`). Keep the existing `set_clip_box` next to it — both may be enabled at once (`protocol/river-window-management-v1.xml:1019`). Test: a stub-server assertion that both requests carry the same content size, and (if the slot floor is touched) the existing clip tests in `src/layout/common.rs:400-456` still hold. The one product-visible consequence to accept: a client that refuses to shrink below a size larger than its slot would now be **cut** instead of overlapping its neighbours. tailrace's configured `min_width` bound already raises the proposal to the client minimum (`src/layout/common.rs:190-207`), so the cut only happens against a client that ignores both.

**Verdict: adopt candidate** (S, low risk); the cut-vs-overlap behaviour is the only thing to confirm.

### C.2 The clip-box branch dedup — do not port

The same commit rewrote the output-intersection clip box from `if … else if …` with a `@min(…, output width)` into two independent `if`s and dropped the `@min` (`src/animation.zig:123-171`). The two forms agree when one edge cuts the window, and disagree when **both** horizontal edges cut — i.e. the window is wider than its output:

- window `x=0,w=3000`, output `x=100,w=1000`:
- old: `clip_x=100`, `clip_width=min(2900,1000)=1000` → covered `[100,1100]`, correct;
- new: `clip_x=100`, then the second branch overwrites `clip_width = out_right - win_left = 1100` → covered `[100,1200]`, 100 px too far right by exactly `out_left - win_left`.

The same algebra applies vertically. River clips only the window's own rendering, so this is invisible on a single output and only shows where a window wider than its output overlaps another output — low severity, but it is a regression, not a refactor, and it belongs in the record. tailrace's `compute_clip_box` still uses the `else if` + `@min` form (`src/layout/common.rs:139-186`), which is correct in that case; keep it. Its tests cover bottom-edge, right-edge and the negative-rect reconfigure case but **not** the both-edges-cut case (`src/layout/common.rs:400-456`), so a regression test there is worth having regardless.

**Verdict: not applicable (do not port the arithmetic).** Take only C.1 from this commit.

### C.3 Proportion clamping and the `2·border` slot floor — already equivalent

**Upstream at HEAD.** `adjust_stack_proportion` and `set_stack_proportion` clamp to `[0,1]` (`src/keybinding.zig:127-153`), the live stack value written at creation is `@min(1.0, …)` (`src/window.zig:239`), and both stack placers floor the slot at `2 * border` (`src/layout.zig:245`, `:279`). The `Window.proportion` field is now assigned as a constant `1.0` and never read (`src/window.zig:228`; `grep '\.proportion' src/*.zig` shows reads only of `Stack.proportion`), so the dead field stays dead.

Two corrections to the previous survey belong here, and one is misattributed by the commit titles:

- §7 said "a rule `open_with_proportion = 2.0` still produces an overflowing slot". That is **no longer true**, and the fix landed in `4afbf96` ("refactor: abbreviate …"), not in `e8cc9b6`: the same commit swapped `Window.proportion = @min(1.0, proportion)` for `1.0` and `Stack.proportion = proportion` for `@min(1.0, proportion)` (`git show 4afbf96 -- src/window.zig`). A behaviour fix is buried in a naming commit.
- The `e8cc9b6` `[0,1]` clamp is the action-level half of the same story (previously `@min(1.0, …)`, no lower bound, with a "refuse if smaller than the border" early return; now `[0,1]` plus a layout floor).

**tailrace today** already has the equivalent, and it is stronger in one respect and weaker in another:

- Every configured width is rejected at parse time unless it is finite and in `(0,1]` (`src/config.rs:38-48`, test `:327-343`).
- Actions clamp to `[0,1]` (`src/keybinding/dispatch.rs:209-216`, `:240-242`) and the single width consumer clamps again as a safety net (`src/layout/scroller.rs:246-267`).
- There is an **implicit** `2·border` floor: when the content width would fall below `bounds.min_width` the consumer returns `min_width + gap + 2·border`, so with the default `min_width = 0` a tiled slot bottoms out at `2·border` (`src/layout/scroller.rs:260-267`). Upstream's explicit `@max(2 * border, …)` is therefore behaviourally equivalent for non-negative bounds.
- The weak spot is that this floor is emergent, and bounds are only checked for `min ≤ max` (`src/config.rs:76-85`), so a negative `min_width` defeats it. One XS hardening (reject negative bounds, or floor explicitly in `width_with_gap`) closes the difference; nothing else is missing.

**Verdict: already equivalent**; old §7's overflow sentence is stale (fixed at `4afbf96`), and the only residue is the implicit floor / unvalidated negative bound.

### C.4 Floating resize minimum — adopt candidate (XS)

Upstream changed the interactive resize clamp from `0` to `2 * border` (`src/seat.zig:57-64`), so a floating window cannot be shrunk below its own border box. tailrace's keyboard path already uses `2 * border` (`src/keybinding/dispatch.rs:196-206`), but the pointer/touch path still clamps to `0` (`src/seat.rs:224-227`), so a drag can produce a window narrower than its frame — an internal inconsistency, and the exact gap this hunk closes. Files/tests: `src/seat.rs:224-227`; the pointer-resize cases in `src/hotplug/pointer.rs` and `src/layout/common.rs:296-340` (`resize_floating` with `min_size = 6`) are the shape to copy.

### C.5 `hide()` early return — no action

The new code `return`s right after `hide()` and so skips the clip request for a hidden window (`src/animation.zig:112-121`). tailrace caches `sent_visible` and `sent_clip` independently and sends lazily on the next visible pass (`src/layout/common.rs:236-270`), so there is nothing to port.

## D. Stack movements — `31eb655`: the §2 conclusion does not change

The refactor reorganises `src/movement.zig` into `moveWindowBetweenStacks` (`:160`), `insertWindowIntoStack` (`:178`), `detachWindowFromStack` (`:209`), `focusWindowInStack` (`:241`), `moveWindowInStack` (`:250`) and `getIndexAtStep` (`:268`), moves the "workspace is floating" guard out of the movement helpers into the action arms (`src/keybinding.zig:253-266`), and fixes a leak by deiniting the stack it empties (`src/movement.zig:195-197`, completed by `04885cb`).

None of that changes the data model: a workspace is still `stack_list` (`src/types.zig:85-101`), a stack still splits its cross axis equally and carries one scroll-axis `proportion` plus `is_maximized` (`src/layout.zig:286-310`), and the per-window `proportion` is still dead (§C.3). Therefore the previous survey's §2 verdict — stacking is a **product decision**, XL, and adopting it means giving up per-window widths — stands verbatim. What the refactor does confirm is that upstream considers stack movement the cross-axis primitive (`moveWindowBetweenStacks` is the only path that creates a stack by moving a window; the other creation site is `addWindow`, `src/window.zig:238-240`) and that it is still a *single-window* operation inside a stack, which is the piece tailrace would have to design independently of `WindowGeom.proportion`.

The old §6 conclusion also survives: `sendStack` still sets `workspace.scrolling_cursor` before the swap (`src/movement.zig:77-107`), layout still consumes it (`src/layout.zig:124`) and clears it (`:143`), and it is still **not** cleared on the no-focused-stack early path (`src/layout.zig:118`). That is the stale-state bug the previous survey warned about; tailrace's `layout_anchor` (`src/types.rs:179`, cleared for overview and 0×0 outputs by `src/layout/mod.rs:28-33`, called at `:43` and `:58`) already takes the cursor on every pass, so it is again ahead of upstream here.

## E. Remaining refactors

**`a929b3f` (seat listener extraction) — already equivalent.** Upstream pulls `pointerAction` (`src/seat.zig:135-176`) and `focusInteractedWindow` (`:181-207`) out of the listener. tailrace has the equivalents: `op_action` (`src/seat.rs:549-586`) and `focus_window` (`src/seat.rs:486-513`), both already called from the `WindowInteraction` arm (`:88-113`). No behaviour change to port; the only visible upstream delta is the `pointerAction` clipping order, covered by §C.1. Files/tests: none.

**`4afbf96` (local naming) — not applicable, with one behavioural rider.** Rust already enforces its own naming and the file is Rust-shaped (`out`/`ws`/`win` style exists in places, e.g. `src/layout/migrate.rs`), so the style half has no analogue. The rider is the proportion-clamp move already recorded in §C.3: it is the commit that makes the previous survey's §7 overflow claim stale. Files/tests: none beyond §C.3.

**`04885cb` (`deinit()` chain) — not applicable.** It adds `Output`/`Workspace`/`Stack`/`Window`/`PendingWindow` `deinit`s and uses them where state is removed (`src/types.zig:37-152`, `src/layout.zig:126-129`, `src/movement.zig:195-197`, `src/window.zig:70-83`), fixing leaks and destroying the river proxies of removed windows. tailrace is Rust: `Drop` and explicit `.destroy()` calls already exist (`src/window.rs:107`, `:361`, `src/layout/mod.rs:196-209`). Nothing to port; the one lesson already holds — a removed output's proxies are destroyed inside the manage pass, which the workspace work in §A.4 relies on.

**`c4a098e` (generated versions) — adopt candidate (XS, optional).** Upstream replaces the hand-written bind versions `4`/`1`/`1` with `X.generated_version` (`src/main.zig:150-190`, matching the `scanner.generate(…, 4/1/1/1)` calls at `build.zig:44-47`) and checks `roundtrip()` (`:121`). tailrace duplicates the same numbers in two places: the `const VERSION` and the bind in `src/app.rs:156-193`, and the opcode tables in `src/hotplug.rs:60-140`. The wayland-rs generated interfaces carry the protocol version (`wayland_client::protocol::__interfaces::*`, re-exported at `src/river.rs:6-8`), so the `const VERSION` literals can be derived from the generated interface instead of restated; the `roundtrip()` check has no direct analogue (wayland-rs pumps the queue and returns results). Files/tests: `src/app.rs:156-193` only; the "older global is fatal" behaviour is already pinned by the version check.

## F. Docs and release commits

**`ca8275d` (README)** — whitespace, `<br>` instead of trailing spaces, a moved demo URL, a shorter config paragraph. No tailrace action. Worth recording only for what it says about 0.8.0's feature list (`Scrolling layout (horizontal or vertical)`, `Workspaces (fixed or dynamic)`, `Animations`), which is the same list the 0.8.0 tag carries.

**`d45feef` / `c8c195e`** — `build.zig.zon:4` moves `0.8.0-dev → 0.8.0` then `→ 0.8.1-dev`. No analogue and none needed; their only role here is the release boundary drawn at the top of this section.

## Sources: `2b92ccb..2c973a6`

Append `src/<file>` or `protocol/<file>` to a tree URL to reach the cited lines.

| Short | Subject | Codeberg tree URL |
|---|---|---|
| `2c973a6` (HEAD) | river-workspace-v1 implementation | <https://codeberg.org/lzj15/rill/src/commit/2c973a67f7eca564406b22e3861da49918a6a41f/> |
| `dc382cc` | workspace protocol vendored | <https://codeberg.org/lzj15/rill/src/commit/dc382ccd8d73ed68b9d5dbaf6d75a5bb9f898d64/> |
| `04885cb` | `deinit()` chain | <https://codeberg.org/lzj15/rill/src/commit/04885cb35841012eee6351cb8ad9a4a9ec64ab8e/> |
| `4afbf96` | abbreviations + clamp move | <https://codeberg.org/lzj15/rill/src/commit/4afbf962b57fd0733284a56e21184c5b9f1ee168/> |
| `c4a098e` | generated versions for globals | <https://codeberg.org/lzj15/rill/src/commit/c4a098ed56139572b1e5441129930f0fb4a782e0/> |
| `a159286` | `layout_override` | <https://codeberg.org/lzj15/rill/src/commit/a15928642c24ee82ddd55415c121e8471cf84298/> |
| `c8c195e` | bump to 0.8.1-dev | <https://codeberg.org/lzj15/rill/src/commit/c8c195e89aae7e3abe5705e154aaab010d4267b9/> |
| `d45feef` | release 0.8.0 | <https://codeberg.org/lzj15/rill/src/commit/d45feefe3c85eceb0b5cb1e3372bffe607508401/> |
| `ca8275d` | README | <https://codeberg.org/lzj15/rill/src/commit/ca8275da158b4809e80b71db83897524e713c44d/> |
| `e8cc9b6` | content clip + clamps | <https://codeberg.org/lzj15/rill/src/commit/e8cc9b66a1e471370aeda42018fab4fa8013188b/> |
| `a929b3f` | seat handler extraction | <https://codeberg.org/lzj15/rill/src/commit/a929b3f6ebf90060fac9383f9f667849544c6834/> |
| `31eb655` | stack movement reorganisation | <https://codeberg.org/lzj15/rill/src/commit/31eb65595123f145200590f47dddd15b6f532a7b/> |
| `0.8.0` tag | release baseline | <https://codeberg.org/lzj15/rill/src/tag/0.8.0/> |
| river `182fd6e` | protocol: add river-workspace-v1 | <https://codeberg.org/river/river/src/commit/182fd6e/> |
| river `f2be3c4` | protocol: fix name attribute | <https://codeberg.org/river/river/src/commit/f2be3c4/> |
| river `dba7e0e` | build: install the workspace XML (current main) | <https://codeberg.org/river/river/src/commit/dba7e0e/> |
| river `4c6595a` | window-management v7 (typing hook) | <https://codeberg.org/river/river/src/commit/4c6595a/> |

- Every commit in `2b92ccb..2c973a6` was read with `git show`; the tree at `2c973a6` was read for `src/{types,workspace,output,layout,movement,keybinding,seat,window,animation,main}.zig`, `build.zig`, `build.zig.zon`, `docs/*.md` and `protocol/river-workspace-v1.xml`. River-side claims cite `/home/oho/as/wayland/river` at `dba7e0e` (`river/Window.zig`, `river/WorkspaceManager.zig`, `river/WorkspaceGroup.zig`, `river/Workspace.zig`, `river/XkbBinding.zig`) and its `protocol/` tree.
- tailrace tree at `3ecb109` (2026-12-08); claims cite `src/…` plus counted line ranges. Protocol equality: `diff` of `protocol/river-workspace-v1.xml` between river `dba7e0e` and rill `2c973a6` returned no differences.
- **No test or build was run** for this delta, so the two runtime-flavoured claims are static readings and marked as such: the both-edges-cut clip overshoot (§C.2) is algebra on the code and the protocol's clip-box coordinate space, and the out-of-range layout index behaviour (§B) is inferred from river storing the value unvalidated. Both are cheap to pin with a stub-server or unit test before acting.
- Not examined: `config.zon`/docs wording changes in `a159286` beyond the config surface (typos in upstream docs are not reproduced), the `wayland-zig` `generated_version` machinery (§E treats it as "read the value the generator emitted", evidenced by the literal/generate pairs), and river's ext-workspace client surface beyond the WM-facing protocol.

