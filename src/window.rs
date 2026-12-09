// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Window lifecycle, ported from rill-ed window.zig.

use wayland_client::{Dispatch, Proxy, QueueHandle};

use crate::actions::PointerAction;
use crate::app::AppData;
use crate::layout::{self, common};
use crate::river::river_window_v1::{self, RiverWindowV1};
use crate::rules::{self, RuleQuery, WindowHome};
use crate::types::{ContentBounds, PendingWindow, Status, Window, WindowGeom};
use crate::wm::WindowManager;
use crate::workspaces;

/// Handle a river_window_v1 event. Returns true when a manage sequence
/// should be requested.
pub fn window_event(
    state: &mut AppData,
    river_window: &RiverWindowV1,
    event: river_window_v1::Event,
    qh: &QueueHandle<AppData>,
) -> bool {
    match &event {
        river_window_v1::Event::Title { title: Some(title) } => {
            set_pending_string(
                &mut state.wm,
                river_window,
                title.clone(),
                PendingField::Title,
            );
        }
        river_window_v1::Event::AppId {
            app_id: Some(app_id),
        } => {
            set_pending_string(
                &mut state.wm,
                river_window,
                app_id.clone(),
                PendingField::AppId,
            );
        }
        // Sent once when the object is created and never again: the value the
        // control socket addresses this window by.
        river_window_v1::Event::Identifier { identifier } => {
            for pending in &mut state.wm.pending_windows {
                if &pending.river_window == river_window {
                    pending.identifier = Some(identifier.clone());
                    break;
                }
            }
        }
        // Sent once when the window object is created, i.e. before the first
        // `dimensions` maps it, so the pending phase has to keep the count.
        river_window_v1::Event::CaptureSessions { count } => {
            for pending in &mut state.wm.pending_windows {
                if &pending.river_window == river_window {
                    pending.capture_sessions = *count;
                    break;
                }
            }
        }
        // The client's own limits arrive before `dimensions` maps it. Without
        // them the layout would hand a window with a minimum width a slot
        // narrower than it can render.
        river_window_v1::Event::DimensionsHint {
            min_width,
            min_height,
            max_width,
            max_height,
        } => {
            for pending in &mut state.wm.pending_windows {
                if &pending.river_window == river_window {
                    pending.bounds = ContentBounds {
                        min_width: *min_width,
                        max_width: *max_width,
                        min_height: *min_height,
                        max_height: *max_height,
                    };
                    break;
                }
            }
        }
        // A window with a parent is a dialog or similar and is floated, like
        // niri. River sends this with the rest of the pending state; a parent
        // set after the window is mapped is ignored (rules are map-time too).
        river_window_v1::Event::Parent { parent } => {
            for pending in &mut state.wm.pending_windows {
                if &pending.river_window == river_window {
                    pending.has_parent = parent.is_some();
                    break;
                }
            }
        }
        _ => {}
    }

    if let river_window_v1::Event::Closed = event {
        // Closed before ever getting dimensions: drop the pending window.
        if let Some(idx) = state
            .wm
            .pending_windows
            .iter()
            .position(|p| &p.river_window == river_window)
        {
            state.wm.pending_windows.swap_remove(idx);
            river_window.destroy();
            return false;
        }
    }

    if let river_window_v1::Event::Dimensions { .. } = event
        && let Some((output_idx, _ws_idx)) = state.wm.current_ws_idx()
        && let Some(idx) = state
            .wm
            .pending_windows
            .iter()
            .position(|p| &p.river_window == river_window)
    {
        let pending = state.wm.pending_windows.swap_remove(idx);
        add_window(&mut state.wm, pending, output_idx, qh);

        layout::update(&mut state.wm);
        state.wm.status = Status::Layout;
        return true;
    }

    // A hidden scratchpad window is not in any workspace, so the workspace
    // search below cannot see it. Handle its lifecycle and the identity state
    // that ctl/Show need, while keeping it invisible.
    if let Some(idx) = crate::scratchpad::hidden_index(&state.wm, river_window) {
        match event {
            river_window_v1::Event::Closed => {
                let window = state.wm.scratchpad.remove(idx);
                forget_closed_window(state, river_window, window.identifier.as_deref());
                crate::overview::prune(state);
            }
            river_window_v1::Event::Title { title } => {
                state.wm.scratchpad[idx].title = title;
            }
            river_window_v1::Event::AppId { app_id } => {
                state.wm.scratchpad[idx].app_id = app_id;
            }
            river_window_v1::Event::CaptureSessions { count } => {
                state.wm.scratchpad[idx].geom.capture_sessions = count;
                if count == 0 {
                    state.wm.scratchpad[idx].geom.forget_sent();
                }
            }
            // Dimensions, fullscreen and pointer/touch requests do not make a
            // stashed window visible. Fullscreen is released on Stash and a
            // later Show always presents it as floating.
            _ => {}
        }
        return false;
    }

    for output_idx in 0..state.wm.outputs.len() {
        for workspace_idx in 0..state.wm.outputs[output_idx].workspace_list.len() {
            if state
                .wm
                .workspace(output_idx, workspace_idx)
                .and_then(|ws| ws.focused_window_idx)
                .is_none()
            {
                continue;
            }
            let Some(win_idx) = state
                .wm
                .workspace(output_idx, workspace_idx)
                .unwrap()
                .window_list
                .iter()
                .position(|w| &w.river_window == river_window)
            else {
                continue;
            };

            match event {
                river_window_v1::Event::Closed => {
                    let workspace = state.wm.workspace_mut(output_idx, workspace_idx).unwrap();
                    let closed_identifier = workspace
                        .remove_window_at(win_idx)
                        .and_then(|window| window.identifier);
                    forget_closed_window(state, river_window, closed_identifier.as_deref());
                    // Keep the overview grid consistent when a window is
                    // closed while the overview is showing it (may cancel
                    // the overview and refocus the pre-overview workspace).
                    crate::overview::prune(state);
                }
                river_window_v1::Event::FullscreenRequested { .. } => {
                    state
                        .wm
                        .workspace_mut(output_idx, workspace_idx)
                        .unwrap()
                        .window_list[win_idx]
                        .geom
                        .is_fullscreen = true;
                }
                river_window_v1::Event::ExitFullscreenRequested => {
                    state
                        .wm
                        .workspace_mut(output_idx, workspace_idx)
                        .unwrap()
                        .window_list[win_idx]
                        .geom
                        .is_fullscreen = false;
                }
                // A mapped window's title changes (a browser tab, a terminal
                // running less): keep it for the window list. Nothing is
                // committed to river, so there is no status to set.
                river_window_v1::Event::Title { title } => {
                    state
                        .wm
                        .workspace_mut(output_idx, workspace_idx)
                        .unwrap()
                        .window_list[win_idx]
                        .title = title;
                    return false;
                }
                river_window_v1::Event::AppId { app_id } => {
                    state
                        .wm
                        .workspace_mut(output_idx, workspace_idx)
                        .unwrap()
                        .window_list[win_idx]
                        .app_id = app_id;
                    return false;
                }
                // While a window is being captured (screencast, window share)
                // the layout stops proposing new dimensions so the stream does
                // not rescale; positions still follow the layout.
                river_window_v1::Event::CaptureSessions { count } => {
                    let geom = &mut state
                        .wm
                        .workspace_mut(output_idx, workspace_idx)
                        .unwrap()
                        .window_list[win_idx]
                        .geom;
                    geom.capture_sessions = count;
                    if count == 0 {
                        // The window kept its size for the whole capture, so
                        // the layout target still has to reach it.
                        geom.forget_sent();
                    }
                }
                // The window asked for an interactive move/resize with the
                // pointer or a touch point (client-side titlebar drag, an
                // xdg_toplevel.resize grip).
                river_window_v1::Event::PointerMoveRequested { seat } => {
                    crate::seat::pointer_op_requested(
                        state,
                        river_window,
                        &seat,
                        PointerAction::MoveWindow,
                    );
                    return false;
                }
                river_window_v1::Event::PointerResizeRequested { seat, .. } => {
                    crate::seat::pointer_op_requested(
                        state,
                        river_window,
                        &seat,
                        PointerAction::ResizeWindow,
                    );
                    return false;
                }
                river_window_v1::Event::TouchMoveRequested { seat, touch_point } => {
                    crate::seat::touch_op_requested(
                        state,
                        river_window,
                        &seat,
                        touch_point,
                        PointerAction::MoveWindow,
                    );
                    return false;
                }
                river_window_v1::Event::TouchResizeRequested {
                    seat, touch_point, ..
                } => {
                    crate::seat::touch_op_requested(
                        state,
                        river_window,
                        &seat,
                        touch_point,
                        PointerAction::ResizeWindow,
                    );
                    return false;
                }
                _ => return false,
            }
            layout::update(&mut state.wm);
            state.wm.status = if state.wm.overview_state.is_some() {
                Status::Overview
            } else {
                Status::Layout
            };
            return false;
        }
    }

    // The window may belong to a detached (removed) output. A closed event
    // for a detached window must still be honored, otherwise the proxy ends
    // up in a restored workspace as a dead window.
    if let river_window_v1::Event::Closed = event {
        let mut closed_identifier = None;
        for detached in state.wm.detached_outputs.values_mut() {
            for workspace in &mut detached.workspace_list {
                if workspace.focused_window_idx.is_none() {
                    continue;
                }
                let Some(win_idx) = workspace
                    .window_list
                    .iter()
                    .position(|w| &w.river_window == river_window)
                else {
                    continue;
                };
                closed_identifier = Some(
                    workspace
                        .remove_window_at(win_idx)
                        .and_then(|window| window.identifier),
                );
                break;
            }
            if closed_identifier.is_some() {
                break;
            }
        }
        if let Some(identifier) = closed_identifier {
            forget_closed_window(state, river_window, identifier.as_deref());
            return false;
        }
    }

    false
}

/// Forget every reference to a window that just closed. The workspace and
/// scratchpad close paths share this so MRU, seat caches, lock focus and the
/// scratchpad prior focus cannot drift apart.
fn forget_closed_window(
    state: &mut AppData,
    river_window: &RiverWindowV1,
    identifier: Option<&str>,
) {
    if let Some(id) = identifier {
        state.wm.mru_remove(id);
    }
    if state.wm.scratchpad_prior_focus.as_ref() == Some(river_window) {
        state.wm.scratchpad_prior_focus = None;
    }
    for seat_state in &mut state.seats {
        if seat_state.last_focused_window.as_ref() == Some(river_window) {
            seat_state.last_focused_window = None;
        }
    }
    if state.wm.lock_focus.as_ref() == Some(river_window) {
        state.wm.lock_focus = None;
    }
    river_window.destroy();
}

enum PendingField {
    Title,
    AppId,
}

fn set_pending_string(
    wm: &mut WindowManager,
    river_window: &RiverWindowV1,
    value: String,
    field: PendingField,
) {
    for pending in &mut wm.pending_windows {
        if &pending.river_window != river_window {
            continue;
        }
        match field {
            PendingField::Title => pending.title = Some(value),
            PendingField::AppId => pending.app_id = Some(value),
        }
        return;
    }
}

/// Move a pending window into the workspace its rules select, or the focused
/// one (rill-ed `add`). A rule naming an output that is not attached opens on
/// the focused output instead.
fn add_window(
    wm: &mut WindowManager,
    pending: PendingWindow,
    focused_output_idx: usize,
    qh: &QueueHandle<AppData>,
) {
    let config = wm.config.clone();
    // A rule may name a workspace that `[[workspace]]` declares but that no
    // path has created yet (the config was changed by a test or before the
    // first output); names exist eagerly, so create it before resolving.
    wm.reconcile_workspace_declarations();
    let placement = rules::resolve(
        &config,
        RuleQuery {
            app_id: pending.app_id.as_deref(),
            title: pending.title.as_deref(),
            has_parent: pending.has_parent,
            client_bounds: pending.bounds,
        },
        focused_output_idx,
        |name| {
            wm.outputs
                .iter()
                .position(|output| output.name.as_deref() == Some(name))
        },
    );
    let (output_idx, workspace_idx) = match &placement.home {
        WindowHome::Scratchpad => (focused_output_idx, None),
        WindowHome::Workspace { output_idx, target } => {
            // A name resolves to its `WorkspaceId` wherever it lives; a
            // number clamps to the trailing empty workspace.
            let (output_idx, workspace_idx) = wm
                .resolve_workspace_target(*output_idx, target.as_ref())
                .unwrap_or((*output_idx, 0));
            (output_idx, Some(workspace_idx))
        }
    };

    let output = &wm.outputs[output_idx];

    // New windows start just off the right edge (or at the centered floating
    // rect) so the first manage pass moves them into place.
    let rightmost = common::initial_rectangle(output.non_exclusive, &config);
    let floating_rect = if placement.is_floating {
        common::center_rectangle(output.non_exclusive, &config, placement.proportion)
    } else {
        rightmost
    };

    let mut start_rect = rightmost;
    start_rect.x = output.non_exclusive.x + output.non_exclusive.width;

    let river_node = pending.river_window.get_node(qh, ());
    let mut geom = WindowGeom::new(placement.proportion, start_rect);
    geom.is_floating = placement.is_floating;
    geom.is_fullscreen = placement.is_fullscreen;
    geom.floating = floating_rect;
    geom.capture_sessions = pending.capture_sessions;
    geom.bounds = placement.bounds;
    let window = Window {
        identifier: pending.identifier,
        title: pending.title,
        app_id: pending.app_id,
        river_window: pending.river_window,
        river_node,
        geom,
        is_scratchpad: workspace_idx.is_none(),
    };

    let Some(workspace_idx) = workspace_idx else {
        // No workspace slot and no focus: the hidden queue owns it until Show.
        crate::scratchpad::push_front(&mut wm.scratchpad, window);
        return;
    };

    let workspace_was_tail =
        workspaces::is_tail(&wm.outputs[output_idx].workspace_list[workspace_idx])
            && workspace_idx + 1 == wm.outputs[output_idx].workspace_list.len();
    let unnamed = wm.outputs[output_idx].workspace_list[workspace_idx]
        .name
        .is_none();
    let output_name = wm.outputs[output_idx].name.clone();
    let workspace = &mut wm.outputs[output_idx].workspace_list[workspace_idx];

    // A new window landing here means the user is actively using this
    // workspace; clear former_output_name so previously-migrated windows
    // stay on this output instead of jumping back on reconnection.
    for w in &mut workspace.window_list {
        w.geom.former_output_name = None;
    }

    let window_idx = workspace.focused_window_idx.map_or(0, |idx| idx + 1);
    workspace.window_list.insert(window_idx, window);
    workspace.focused_window_idx = Some(window_idx);

    // Unnamed workspaces follow the output where they are used; a consumed
    // tail grows a fresh one so there is always a place for the next window.
    if unnamed {
        workspace.home_output = output_name;
    }
    if workspace_was_tail {
        wm.ensure_tail(output_idx);
    }
}

impl Dispatch<RiverWindowV1, ()> for AppData {
    fn event(
        state: &mut Self,
        proxy: &RiverWindowV1,
        event: <RiverWindowV1 as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        qh: &QueueHandle<Self>,
    ) {
        let needs_manage = window_event(state, proxy, event, qh);
        if needs_manage {
            state.manage_dirty();
        }
    }
}
