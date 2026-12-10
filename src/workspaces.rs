// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Dynamic workspace-list rules: the trailing empty workspace, numeric
//! position resolution and pruning.
//!
//! These are the parts of the workspace model that do not need the
//! `WindowManager`: they operate on a single output's list and are total over
//! empty and short lists.

use crate::types::{Workspace, WorkspaceId};

/// The tail is an unnamed, empty workspace. The last workspace of an output
/// must be one; only the focused, empty workspace may also be one elsewhere in
/// the list (it stays until focus leaves).
pub fn is_tail(workspace: &Workspace) -> bool {
    workspace.name.is_none() && workspace.window_list.is_empty()
}

/// Index of the trailing empty workspace, if the list ends with one.
pub fn tail_index(workspaces: &[Workspace]) -> Option<usize> {
    workspaces
        .len()
        .checked_sub(1)
        .filter(|&idx| is_tail(&workspaces[idx]))
}

/// Resolve a 1-based workspace position against a live list.
///
/// Positions are not slots: a position past the end clamps to the trailing
/// workspace, so numeric shortcuts can reach a new workspace without creating
/// a chain of empties. Zero is not a workspace (the config rejects it; the
/// action layer treats it as a no-op).
pub fn number_index(number: usize, len: usize) -> Option<usize> {
    if number == 0 || len == 0 {
        None
    } else {
        Some(number.min(len) - 1)
    }
}

/// Append a tail unless the list already ends with one.
pub fn ensure_tail(workspaces: &mut Vec<Workspace>, new_workspace: impl FnOnce() -> Workspace) {
    if tail_index(workspaces).is_none() {
        workspaces.push(new_workspace());
    }
}

/// Drop empty, unnamed workspaces that are not focused, then restore the tail
/// and the last-two-empty invariant.
///
/// A focused empty workspace stays until focus leaves it. Named workspaces
/// stay even when empty. If the last two workspaces are both empty and
/// unnamed, the focused one wins when one is focused; otherwise the last one
/// wins. Exactly one trailing empty workspace remains.
pub fn prune(
    workspaces: &mut Vec<Workspace>,
    focused: WorkspaceId,
    new_workspace: impl FnOnce() -> Workspace,
) {
    let original_tail = tail_index(workspaces);
    let mut idx = 0;
    workspaces.retain(|workspace| {
        let keep = workspace.id == focused
            || workspace.name.is_some()
            || !workspace.window_list.is_empty()
            || Some(idx) == original_tail;
        idx += 1;
        keep
    });

    if workspaces.len() >= 2 {
        let last = workspaces.len() - 1;
        if is_tail(&workspaces[last - 1]) && is_tail(&workspaces[last]) {
            match focused {
                id if workspaces[last - 1].id == id => {
                    workspaces.remove(last);
                }
                id if workspaces[last].id == id => {
                    workspaces.remove(last - 1);
                }
                _ => {
                    workspaces.remove(last - 1);
                }
            }
        }
    }

    ensure_tail(workspaces, new_workspace);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_clamps_to_the_tail_and_rejects_zero() {
        assert_eq!(number_index(1, 3), Some(0));
        assert_eq!(number_index(2, 3), Some(1));
        assert_eq!(number_index(3, 3), Some(2));
        assert_eq!(number_index(9, 3), Some(2), "past the end uses the tail");
        assert_eq!(number_index(0, 3), None);
        assert_eq!(number_index(1, 0), None);
    }
}
