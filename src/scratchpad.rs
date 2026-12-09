// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The global scratchpad queue and its transitions.
//!
//! Hidden scratchpad windows live only in `WindowManager::scratchpad`; a
//! shown scratchpad window lives in a workspace as a floating window and is
//! marked by `Window::is_scratchpad`, so it is never owned twice.

use crate::layout::common;
use crate::river::river_window_v1::RiverWindowV1;
use crate::types::{Rectangle, Window};
use crate::wm::WindowManager;

/// Put a newly stashed window at the front: the next Show takes it.
pub(crate) fn push_front<T>(queue: &mut Vec<T>, item: T) {
    queue.insert(0, item);
}

/// Take the next window to show.
pub(crate) fn pop_front<T>(queue: &mut Vec<T>) -> Option<T> {
    if queue.is_empty() {
        None
    } else {
        Some(queue.remove(0))
    }
}

/// Put a retracted window at the back so repeated cycles visit every entry.
pub(crate) fn push_back<T>(queue: &mut Vec<T>, item: T) {
    queue.push(item);
}

/// Remove a specific window, preserving the order of the others.
pub(crate) fn take_at<T>(queue: &mut Vec<T>, idx: usize) -> Option<T> {
    (idx < queue.len()).then(|| queue.remove(idx))
}

/// The single shown scratchpad window, if any. Scanning workspaces keeps this
/// derived rather than adding a second index that could go stale on close.
pub(crate) fn shown_location(wm: &WindowManager) -> Option<(usize, usize, usize)> {
    for (output_idx, output) in wm.outputs.iter().enumerate() {
        for (workspace_idx, workspace) in output.workspace_list.iter().enumerate() {
            if let Some(window_idx) = workspace
                .window_list
                .iter()
                .position(|window| window.is_scratchpad)
            {
                return Some((output_idx, workspace_idx, window_idx));
            }
        }
    }
    None
}

/// Index in the hidden queue for a river window proxy.
pub(crate) fn hidden_index(wm: &WindowManager, river_window: &RiverWindowV1) -> Option<usize> {
    wm.scratchpad
        .iter()
        .position(|window| &window.river_window == river_window)
}

/// Index in the hidden queue for a control-socket identifier.
pub(crate) fn hidden_id_index(wm: &WindowManager, id: &str) -> Option<usize> {
    wm.scratchpad
        .iter()
        .position(|window| window.identifier.as_deref() == Some(id))
}

/// Remove a window from a workspace, repairing the focused index exactly as
/// the close path does. Returns None for an out-of-range index.
fn remove_window_at(
    wm: &mut WindowManager,
    output_idx: usize,
    workspace_idx: usize,
    window_idx: usize,
) -> Option<Window> {
    let workspace = wm.workspace_mut(output_idx, workspace_idx)?;
    workspace.remove_window_at(window_idx)
}

fn intersects(a: Rectangle, b: Rectangle) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// Put a stored floating rectangle on the target output. Keep it when it is
/// already there; move it inside when it is partly outside; center it when it
/// came from a different output or has no useful size.
fn place_floating(window: &mut Window, target: Rectangle, config: &crate::types::Config) {
    let floating = window.geom.floating;
    if floating.width <= 0 || floating.height <= 0 || !intersects(floating, target) {
        window.geom.floating = common::center_rectangle(target, config, window.geom.proportion);
    } else {
        common::clamp_floating_into_output(&mut window.geom, target);
    }
}

/// Whether the focused output/workspace can accept a shown scratchpad window.
fn can_show(wm: &WindowManager) -> bool {
    wm.current_ws_idx()
        .and_then(|(output_idx, workspace_idx)| {
            wm.outputs
                .get(output_idx)
                .filter(|output| !output.is_removed)
                .map(|output| (output, workspace_idx))
        })
        .is_some()
}

/// Scratchpad membership and presentation shared by Stash and Show.
fn reset_scratchpad_window(window: &mut Window) {
    window.is_scratchpad = true;
    window.geom.is_floating = true;
    window.geom.is_fullscreen = false;
    window.geom.forget_fullscreen();
    window.geom.is_maximized_to_edges = false;
    window.geom.finish = None;
    window.geom.drag_origin = None;
    // A role change invalidates the request caches. Clearing sent_visible
    // makes a same-cycle Stash/Show resend visibility; clearing sent_current
    // keeps skip_if_at_rest from dropping a same-position finish before
    // place_window can resend show for a stashed floating window.
    window.geom.sent_visible = None;
    window.geom.sent_current = None;
}

/// Show a window, returning it to the front of the hidden queue if the
/// focused output/workspace disappeared between the caller's check and here.
fn show_with_rollback(wm: &mut WindowManager, window: Window) -> bool {
    match show_at_focused_workspace(wm, window) {
        Ok(()) => true,
        Err(window) => {
            push_front(&mut wm.scratchpad, *window);
            false
        }
    }
}

/// Show a window on the focused workspace. The caller has already removed it
/// from either the hidden queue or its previous workspace.
fn show_at_focused_workspace(
    wm: &mut WindowManager,
    mut window: Window,
) -> Result<(), Box<Window>> {
    let Some((output_idx, workspace_idx)) = wm.current_ws_idx() else {
        return Err(Box::new(window));
    };
    if wm
        .outputs
        .get(output_idx)
        .is_none_or(|output| output.is_removed)
    {
        return Err(Box::new(window));
    }
    let non_exclusive = wm.outputs[output_idx].non_exclusive;
    let config = wm.config.clone();
    let prior_focus = wm
        .workspace(output_idx, workspace_idx)
        .and_then(|workspace| {
            workspace
                .focused_window()
                .map(|focused| focused.river_window.clone())
        });

    reset_scratchpad_window(&mut window);
    place_floating(&mut window, non_exclusive, &config);

    let identifier = window.identifier.clone();
    let workspace_was_tail =
        crate::workspaces::is_tail(&wm.outputs[output_idx].workspace_list[workspace_idx])
            && workspace_idx + 1 == wm.outputs[output_idx].workspace_list.len();
    let workspace = wm
        .workspace_mut(output_idx, workspace_idx)
        .expect("focused workspace exists");
    let window_idx = workspace.window_list.len();
    workspace.window_list.push(window);
    workspace.focused_window_idx = Some(window_idx);
    if workspace_was_tail {
        wm.ensure_tail(output_idx);
    }
    wm.scratchpad_prior_focus = prior_focus;
    if let Some(id) = identifier {
        wm.mru_promote(&id);
    }
    Ok(())
}

/// Stash the focused managed window. Returns false when there is nothing
/// eligible to stash.
pub(crate) fn stash(wm: &mut WindowManager) -> bool {
    let Some((output_idx, workspace_idx)) = wm.current_ws_idx() else {
        return false;
    };
    let Some(window_idx) = wm
        .workspace(output_idx, workspace_idx)
        .and_then(|workspace| workspace.focused_window_idx)
    else {
        return false;
    };
    let Some(window) = wm
        .workspace(output_idx, workspace_idx)
        .and_then(|workspace| workspace.window_list.get(window_idx))
    else {
        return false;
    };
    if window.geom.is_closing {
        return false;
    }
    if window.is_scratchpad {
        return retract_visible(wm);
    }

    let non_exclusive = wm.outputs[output_idx].non_exclusive;
    let config = wm.config.clone();
    let was_floating = window.geom.is_floating;
    let identifier = window.identifier.clone();
    let river_window = window.river_window.clone();
    let Some(mut window) = remove_window_at(wm, output_idx, workspace_idx, window_idx) else {
        return false;
    };
    if !was_floating {
        window.geom.floating =
            common::center_rectangle(non_exclusive, &config, window.geom.proportion);
    }
    reset_scratchpad_window(&mut window);
    push_front(&mut wm.scratchpad, window);
    if let Some(id) = identifier {
        wm.mru_remove(&id);
    }
    if wm.scratchpad_prior_focus.as_ref() == Some(&river_window) {
        wm.scratchpad_prior_focus = None;
    }
    true
}

/// Show the front hidden window, if any. The caller must ensure no other
/// scratchpad window is shown.
pub(crate) fn show_front(wm: &mut WindowManager) -> bool {
    if shown_location(wm).is_some() || !can_show(wm) {
        return false;
    }
    let Some(window) = pop_front(&mut wm.scratchpad) else {
        return false;
    };
    show_with_rollback(wm, window)
}

/// Retract the shown scratchpad window, if any.
pub(crate) fn retract_visible(wm: &mut WindowManager) -> bool {
    let Some((output_idx, workspace_idx, window_idx)) = shown_location(wm) else {
        return false;
    };
    let Some(window) = remove_window_at(wm, output_idx, workspace_idx, window_idx) else {
        return false;
    };
    let identifier = window.identifier.clone();
    push_back(&mut wm.scratchpad, window);
    if let Some(id) = identifier {
        wm.mru_remove(&id);
    }

    if let Some(prior) = wm.scratchpad_prior_focus.take()
        && let Some((prior_output, prior_workspace, prior_idx)) = wm.locate_window(&prior)
        && Some((prior_output, prior_workspace)) == wm.current_ws_idx()
    {
        wm.outputs[prior_output].workspace_list[prior_workspace].focused_window_idx =
            Some(prior_idx);
    }
    true
}

/// Show a specific hidden scratchpad window, retracting any other shown one
/// first. This is the ctl `focus <id>` path, not the LIFO toggle.
pub(crate) fn show_specific(wm: &mut WindowManager, id: &str) -> bool {
    if hidden_id_index(wm, id).is_none() || !can_show(wm) {
        return false;
    }
    if shown_location(wm).is_some() {
        retract_visible(wm);
    }
    let Some(idx) = hidden_id_index(wm, id) else {
        return false;
    };
    let Some(window) = take_at(&mut wm.scratchpad, idx) else {
        return false;
    };
    show_with_rollback(wm, window)
}

/// The one-key toggle: retract on the focused workspace, summon a shown
/// window from elsewhere, or show the next hidden window.
pub(crate) fn toggle(wm: &mut WindowManager) -> bool {
    if let Some((output_idx, workspace_idx, window_idx)) = shown_location(wm) {
        let Some(current) = wm.current_ws_idx() else {
            return false;
        };
        if (output_idx, workspace_idx) == current {
            return retract_visible(wm);
        }
        if !can_show(wm) {
            return false;
        }
        if let Some(window) = remove_window_at(wm, output_idx, workspace_idx, window_idx) {
            return show_with_rollback(wm, window);
        }
        return false;
    }
    show_front(wm)
}

/// Retract a shown scratchpad window on an output that is going away, without
/// migrating or closing it.
pub(crate) fn retract_on_output(wm: &mut WindowManager, output_idx: usize) -> bool {
    let Some((shown_output, workspace_idx, window_idx)) = shown_location(wm) else {
        return false;
    };
    if shown_output != output_idx {
        return false;
    }
    let Some(window) = remove_window_at(wm, shown_output, workspace_idx, window_idx) else {
        return false;
    };
    let identifier = window.identifier.clone();
    push_back(&mut wm.scratchpad, window);
    if let Some(id) = identifier {
        wm.mru_remove(&id);
    }
    wm.scratchpad_prior_focus = None;
    true
}

/// Ask every hidden scratchpad window to hide during the manage pass. This is
/// also where a stashed fullscreen window is released: the request is
/// idempotent and must be inside the manage sequence.
pub(crate) fn hide_hidden(wm: &mut WindowManager) {
    for window in &mut wm.scratchpad {
        if window.geom.sent_visible == Some(false) {
            continue;
        }
        window.river_window.exit_fullscreen();
        window.geom.forget_fullscreen();
        window.river_window.hide();
        window.geom.sent_visible = Some(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_is_lifo_on_stash_and_round_robins_on_retract() {
        let mut queue = Vec::new();
        push_front(&mut queue, 'a');
        push_front(&mut queue, 'b');
        assert_eq!(pop_front(&mut queue), Some('b'));
        push_back(&mut queue, 'b');
        assert_eq!(pop_front(&mut queue), Some('a'));
        push_back(&mut queue, 'a');
        assert_eq!(pop_front(&mut queue), Some('b'));
    }

    #[test]
    fn show_specific_takes_the_requested_entry_not_the_front() {
        let mut queue = vec!['a', 'b', 'c'];
        assert_eq!(take_at(&mut queue, 1), Some('b'));
        assert_eq!(queue, vec!['a', 'c']);
    }

    #[test]
    fn an_empty_queue_has_nothing_to_show() {
        let mut queue: Vec<char> = Vec::new();
        assert_eq!(pop_front(&mut queue), None);
        assert_eq!(take_at(&mut queue, 0), None);
    }
}
