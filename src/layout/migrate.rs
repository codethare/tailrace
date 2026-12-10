// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: 0BSD

//! Output removal and return: moving whole workspaces between outputs.
//!
//! A workspace is the unit that moves. Its `home_output` records where it
//! belongs; removal never rewrites it, so nested removals preserve the
//! original home and a same-name output can take its workspaces back.

use crate::types::Workspace;
use crate::wm::WindowManager;
use crate::workspaces;

/// Close windows whose close was requested in this manage sequence.
///
/// The old catch-all exited fullscreen for closing and near-fullscreen-rect
/// windows here; it was replaced per protected class:
/// - client exit and manual toggle: `snap_to_finish` reconciliation
///   (`window_fullscreen_requests_toggle_and_fill_output`,
///   `a_manual_fullscreen_toggle_wins_over_the_rule_and_reload_does_not_replay`);
/// - output removal/return: `forget_output_state` below
///   (`removing_a_fullscreen_outputs_releases_its_handoff`);
/// - overview: `overview::apply_borders`
///   (`fullscreen_is_restored_after_cancelling_the_overview`);
/// - scratchpad stash/show: `scratchpad::reset_scratchpad_window` and
///   `hide_hidden` (`stash_clears_fullscreen_and_maximize_and_forces_floating`);
/// - pooled/restored workspaces: `forget_fullscreen` in `wm`/`layout::apply`.
///
/// Regression tests live with those call sites; do not reintroduce a catch-all.
pub(super) fn close_closing_windows(wm: &mut WindowManager, output_idx: usize) {
    for workspace in &mut wm.outputs[output_idx].workspace_list {
        for window in &mut workspace.window_list {
            if window.geom.is_closing {
                window.river_window.close();
            }
        }
    }
}

/// Forget compositor-side state that described the output a window is
/// leaving, so the next pass re-sends geometry and re-hands fullscreen off to
/// the new output. `exit_fullscreen` releases the old handoff; it is harmless
/// for a window coming out of the no-output pool, whose output is already
/// gone.
fn forget_output_state(workspace: &mut Workspace) {
    for window in &mut workspace.window_list {
        window.forget_output_state();
    }
}

/// Merge a removed output's workspaces into the primary surviving output,
/// before its tail, preserving relative order. Home is not rewritten: a
/// workspace visiting from another output keeps that output as home. The
/// settle pass afterwards prunes empty/unfocused unnamed workspaces (including
/// the removed output's tail) and restores the one-tail invariant.
pub(super) fn merge_output_workspaces(
    wm: &mut WindowManager,
    removed_idx: usize,
    survivor_idx: usize,
) {
    let mut removed = std::mem::take(&mut wm.outputs[removed_idx].workspace_list);
    for workspace in &mut removed {
        forget_output_state(workspace);
    }
    let survivor = &mut wm.outputs[survivor_idx];
    let insert_idx =
        workspaces::tail_index(&survivor.workspace_list).unwrap_or(survivor.workspace_list.len());
    survivor
        .workspace_list
        .splice(insert_idx..insert_idx, removed);
}

/// Keep a removed output's workspaces in the no-output pool when nothing
/// survives. Home is preserved so a same-name output restores them, and a
/// different output merges them by the same rules. Pooled windows cannot be
/// focused, so drop them from the MRU before any action can name them.
pub(super) fn pool_output_workspaces(wm: &mut WindowManager, removed_idx: usize) {
    let removed = std::mem::take(&mut wm.outputs[removed_idx].workspace_list);
    for workspace in &removed {
        for window in &workspace.window_list {
            if let Some(id) = window.identifier.as_deref() {
                wm.mru_remove(id);
            }
        }
    }
    wm.workspace_pool.extend(removed);
}

/// Move every workspace whose home is an attached output's name back to it,
/// from the no-output pool and from other outputs, preserving relative order.
/// The saved focused workspace is restored when it still exists.
///
/// Home is intentionally left in place: the same workspace must be able to go
/// home again after a later removal. Named workspaces stay attached across
/// activity; unnamed workspaces adopt the output where a window is created on
/// them or moved onto them. For both, only an explicit move/assign changes
/// home in this restore path.
pub(super) fn restore_home_workspaces(wm: &mut WindowManager) -> bool {
    let mut changed = false;
    for target_idx in 0..wm.outputs.len() {
        if wm.outputs[target_idx].is_removed {
            continue;
        }
        let Some(name) = wm.outputs[target_idx].name.clone() else {
            continue;
        };
        let memory = wm.output_memory.remove(&name);
        let mut moved: Vec<Workspace> = Vec::new();

        let mut pool_idx = 0;
        while pool_idx < wm.workspace_pool.len() {
            if wm.workspace_pool[pool_idx].home_output.as_deref() == Some(name.as_str()) {
                moved.push(wm.workspace_pool.remove(pool_idx));
            } else {
                pool_idx += 1;
            }
        }

        for source_idx in 0..wm.outputs.len() {
            if source_idx == target_idx || wm.outputs[source_idx].is_removed {
                continue;
            }
            let mut ws_idx = 0;
            while ws_idx < wm.outputs[source_idx].workspace_list.len() {
                if wm.outputs[source_idx].workspace_list[ws_idx]
                    .home_output
                    .as_deref()
                    == Some(name.as_str())
                {
                    let workspace = wm.outputs[source_idx].workspace_list.remove(ws_idx);
                    if wm.outputs[source_idx].focused_workspace == workspace.id {
                        let replacement_idx = ws_idx.min(
                            wm.outputs[source_idx]
                                .workspace_list
                                .len()
                                .saturating_sub(1),
                        );
                        if let Some(replacement) =
                            wm.outputs[source_idx].workspace_list.get(replacement_idx)
                        {
                            wm.outputs[source_idx].focused_workspace = replacement.id;
                        }
                    }
                    moved.push(workspace);
                } else {
                    ws_idx += 1;
                }
            }
        }

        if moved.is_empty() && memory.is_none() {
            continue;
        }
        changed = true;
        let first_restored = moved.first().map(|workspace| workspace.id);
        for workspace in &mut moved {
            forget_output_state(workspace);
        }
        {
            let target = &mut wm.outputs[target_idx];
            let insert_idx = workspaces::tail_index(&target.workspace_list)
                .unwrap_or(target.workspace_list.len());
            for (offset, workspace) in moved.into_iter().enumerate() {
                target.workspace_list.insert(insert_idx + offset, workspace);
            }
            let saved_focus = memory
                .filter(|memory| {
                    target
                        .workspace_list
                        .iter()
                        .any(|workspace| workspace.id == memory.focused_workspace)
                })
                .map(|memory| memory.focused_workspace);
            let fallback_focus = first_restored
                .filter(|&id| {
                    target
                        .workspace_list
                        .iter()
                        .any(|workspace| workspace.id == id)
                })
                .or_else(|| {
                    target
                        .workspace_list
                        .iter()
                        .find(|workspace| !workspaces::is_tail(workspace))
                        .map(|workspace| workspace.id)
                });
            target.focused_workspace = saved_focus
                .or(fallback_focus)
                .or_else(|| target.workspace_list.last().map(|workspace| workspace.id))
                .unwrap_or(target.focused_workspace);
        }
        // `output::add` focuses every new output. If the returning output
        // contains the workspace that was focused before it appeared, global
        // focus follows that workspace home; otherwise only an output that
        // was in use at removal takes focus back. An unfocused returning
        // output leaves the prior focus where it was.
        let prior_focus = wm.outputs[target_idx].focus_before_add;
        let prior_here = prior_focus.filter(|id| {
            wm.outputs[target_idx]
                .workspace_list
                .iter()
                .any(|workspace| workspace.id == *id)
        });
        if let Some(prior) = prior_here {
            wm.outputs[target_idx].focused_workspace = prior;
            wm.focused_output_idx = Some(target_idx);
            wm.needs_pointer_warp = true;
        } else if memory.is_some_and(|memory| memory.was_focused) {
            wm.focused_output_idx = Some(target_idx);
            wm.needs_pointer_warp = true;
        } else if let Some((output_idx, _)) = prior_focus.and_then(|id| wm.locate_workspace(id)) {
            wm.focused_output_idx = Some(output_idx);
        }
    }
    changed
}

/// Fixup `focused` after `removed_idx` is removed in order from a list of
/// `old_len` entries (rill-ed layout.zig, unit-tested there too).
pub(super) fn fixup_indices_after_output_removal(
    focused: &mut Option<usize>,
    removed_idx: usize,
    old_len: usize,
) {
    if let Some(foi) = *focused {
        if foi == removed_idx {
            if old_len > 1 {
                *focused = Some(removed_idx.min(old_len - 2));
            } else {
                *focused = None;
            }
        } else if foi > removed_idx {
            *focused = Some(foi - 1);
        }
    }
}
