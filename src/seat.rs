// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Seat handling: pointer bindings, pointer ops (move/resize), layer-shell
//! seat focus tracking. Ported from rill-ed seat.zig.

use wayland_client::{Dispatch, Proxy, QueueHandle};

use crate::actions::PointerAction;
use crate::app::{AppData, PointerBindingEntry};
use crate::layout;
use crate::river::river_layer_shell_seat_v1::RiverLayerShellSeatV1;
use crate::river::river_pointer_binding_v1::RiverPointerBindingV1;
use crate::river::river_seat_v1::{self, RiverSeatV1};
use crate::river::river_window_v1::RiverWindowV1;
use crate::types::Status;
use crate::wm::LayerShellFocus;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;

/// A new river seat appeared (river_window_manager_v1.seat event): apply the
/// per-seat setup that does not depend on input.
pub fn seat_added(state: &mut AppData, river_seat: &RiverSeatV1, qh: &QueueHandle<AppData>) {
    if let Some(cursor) = state.wm.config.cursor.clone() {
        river_seat.set_xcursor_theme(cursor.theme.clone(), cursor.size);
    }
    let layer_shell = state.river_layer_shell.clone();
    if let (Some(layer_shell), Some(seat_state)) = (layer_shell, state.seat_mut(river_seat)) {
        seat_state.layer_shell_seat = Some(layer_shell.get_seat(river_seat, qh, ()));
    }
}

pub fn seat_event(
    state: &mut AppData,
    seat: &RiverSeatV1,
    event: <RiverSeatV1 as Proxy>::Event,
) -> bool {
    // Handled before the focus guards below: the wl_seat must be bound even
    // while no output or window exists yet (startup ordering, hotplug).
    if let river_seat_v1::Event::WlSeat { name } = event {
        let version = state.wl_seat_version;
        let wl_seat = state.registry.bind(name, version, &state.qh, ());
        if let Some(seat_state) = state.seat_mut(seat) {
            seat_state.wl_seat = Some(wl_seat);
        }
        return false;
    }
    let (output_idx, workspace_idx) = match state.wm.current_ws_idx() {
        Some(v) => v,
        None => return false,
    };
    let focused_win_idx = match state
        .wm
        .workspace(output_idx, workspace_idx)
        .and_then(|ws| ws.focused_window_idx)
    {
        Some(v) => v,
        None => return false,
    };

    match event {
        // During overview, hovering a window highlights it (macOS Mission
        // Control style).
        river_seat_v1::Event::PointerEnter { window } => {
            let Some(ov_state) = &mut state.wm.overview_state else {
                // Focus-follows-pointer (sloppy focus): hovering a window
                // refocuses it exactly like clicking. No window under the
                // pointer -> no change.
                if state.wm.config.focus_follows_pointer && focus_window(state, &window) {
                    layout::update(&mut state.wm);
                    state.wm.status = Status::Layout;
                }
                return false;
            };
            if let Some(idx) = ov_state
                .entries
                .iter()
                .position(|entry| entry.window == window)
                && ov_state.highlighted != idx
            {
                ov_state.highlighted = idx;
                state.wm.status = Status::Overview;
                return true;
            }
            false
        }
        // Keep the last hover highlight; pointer_leave does not clear it.
        river_seat_v1::Event::PointerLeave => false,

        river_seat_v1::Event::WindowInteraction { window } => {
            // During overview, clicking a window selects it.
            if state.wm.overview_state.is_some() {
                let idx = state
                    .wm
                    .overview_state
                    .as_ref()
                    .unwrap()
                    .entries
                    .iter()
                    .position(|entry| entry.window == window);
                if let Some(idx) = idx {
                    crate::overview::select_index(state, idx);
                    layout::update(&mut state.wm);
                    state.wm.status = Status::Layout;
                }
                return false;
            }

            if focus_window(state, &window) {
                layout::update(&mut state.wm);
                state.wm.status = Status::Layout;
            }
            false
        }
        river_seat_v1::Event::OpDelta { dx, dy } => {
            let action = match &state.wm.status {
                Status::PointerAction { action, .. } => *action,
                _ => return false,
            };
            apply_op_delta(
                state,
                output_idx,
                workspace_idx,
                focused_win_idx,
                action,
                dx,
                dy,
            );
            false
        }
        river_seat_v1::Event::OpDeltaTouch {
            touch_point,
            dx,
            dy,
        } => {
            let action = match state.wm.status {
                Status::TouchAction {
                    action,
                    touch_point: current,
                    ..
                } if current == touch_point => action,
                _ => return false,
            };
            apply_op_delta(
                state,
                output_idx,
                workspace_idx,
                focused_win_idx,
                action,
                dx,
                dy,
            );
            false
        }
        river_seat_v1::Event::OpCancelTouch { touch_point } => {
            // Palm rejection: behave as if the operation never started.
            if matches!(
                state.wm.status,
                Status::TouchAction { touch_point: current, .. } if current == touch_point
            ) {
                cancel_op(state, output_idx, workspace_idx, focused_win_idx);
            }
            false
        }
        river_seat_v1::Event::OpReleaseTouch { touch_point } => {
            if matches!(
                state.wm.status,
                Status::TouchAction { touch_point: current, .. } if current == touch_point
            ) {
                end_op(state, seat, output_idx, workspace_idx, focused_win_idx);
            }
            false
        }
        river_seat_v1::Event::Removed => {
            seat_removed(state, seat);
            false
        }
        // Inert events, including v7 keyboard_input: river only sends it after
        // notify_next_keyboard_input, which tailrace never requests.
        river_seat_v1::Event::WlSeat { .. }
        | river_seat_v1::Event::ShellSurfaceInteraction { .. }
        | river_seat_v1::Event::PointerPosition { .. }
        | river_seat_v1::Event::KeyboardInput => false,
        river_seat_v1::Event::OpRelease => {
            end_op(state, seat, output_idx, workspace_idx, focused_win_idx);
            false
        }
    }
}

/// Apply a cumulative op delta to the op's window: it follows the pointer or
/// touch point, clamped to the output (rill-ed op handling).
fn apply_op_delta(
    state: &mut AppData,
    output_idx: usize,
    workspace_idx: usize,
    window_idx: usize,
    action: PointerAction,
    dx: i32,
    dy: i32,
) {
    let Some(origin) = state
        .wm
        .workspace_mut(output_idx, workspace_idx)
        .unwrap()
        .window_list
        .get_mut(window_idx)
        .and_then(|w| w.geom.drag_origin)
    else {
        return;
    };
    let output_rect = state.wm.outputs[output_idx].rectangle;
    let min_size = 2 * state.wm.config.border.width as i32;
    let workspace = state.wm.workspace_mut(output_idx, workspace_idx).unwrap();
    let geom = &mut workspace.window_list[window_idx].geom;

    let output_left = output_rect.x;
    let output_right = output_rect.x + output_rect.width;
    let output_top = output_rect.y;
    let output_bottom = output_rect.y + output_rect.height;

    match action {
        PointerAction::MoveWindow => {
            let width = geom.current.width;
            let height = geom.current.height;
            geom.floating.x = (origin.x + dx).clamp(output_left, output_right - width);
            geom.floating.y = (origin.y + dy).clamp(output_top, output_bottom - height);
        }
        PointerAction::ResizeWindow => {
            geom.floating.width =
                (origin.width + dx).clamp(min_size, output_right - geom.current.x);
            geom.floating.height =
                (origin.height + dy).clamp(min_size, output_bottom - geom.current.y);
        }
    }
    geom.current = geom.floating;
}

/// End an operation, keeping the geometry it reached.
fn end_op(
    state: &mut AppData,
    seat: &RiverSeatV1,
    output_idx: usize,
    workspace_idx: usize,
    window_idx: usize,
) {
    if let Some(window) = state
        .wm
        .workspace_mut(output_idx, workspace_idx)
        .and_then(|ws| ws.window_list.get_mut(window_idx))
    {
        window.geom.drag_origin = None;
    }
    // Hand the cursor back to the focused client, on the seat that dragged.
    if let Some(device) = state
        .seat(seat)
        .and_then(|seat_state| seat_state.cursor_shape.as_ref())
    {
        // river ignores the serial for the WM (river_seat_v1 v4).
        device.set_shape(0, Shape::Default);
    }
    state.wm.status = Status::None;
}

/// End an operation as if it never started (touch cancellation: the contact
/// may have been a palm from the beginning).
fn cancel_op(state: &mut AppData, output_idx: usize, workspace_idx: usize, window_idx: usize) {
    if let Some(window) = state
        .wm
        .workspace_mut(output_idx, workspace_idx)
        .and_then(|ws| ws.window_list.get_mut(window_idx))
        && let Some(origin) = window.geom.drag_origin.take()
    {
        window.geom.floating = origin;
        window.geom.current = origin;
    }
    state.wm.status = Status::None;
}

/// Only floating, non-fullscreen windows can be moved or resized: the layout
/// owns the geometry of everything else.
fn is_draggable(wm: &crate::wm::WindowManager, location: (usize, usize, usize)) -> bool {
    wm.workspace(location.0, location.1)
        .and_then(|ws| ws.window_list.get(location.2))
        .is_some_and(|window| window.geom.is_floating && !window.geom.is_fullscreen)
}

/// Remember the geometry an interactive op starts from and take the cursor
/// shape. One op at a time: a second seat pressing a move binding while a drag
/// runs is ignored instead of stealing the status.
fn begin_op(state: &mut AppData, location: (usize, usize, usize), status: Status) -> bool {
    let (action, seat) = match &status {
        Status::PointerAction { action, seat } => (*action, seat.clone()),
        Status::TouchAction { action, seat, .. } => (*action, seat.clone()),
        _ => return false,
    };
    if matches!(
        state.wm.status,
        Status::PointerAction { .. } | Status::TouchAction { .. }
    ) {
        return false;
    }
    if !is_draggable(&state.wm, location) {
        return false;
    }
    let (output_idx, workspace_idx, window_idx) = location;
    let Some(window) = state
        .wm
        .workspace_mut(output_idx, workspace_idx)
        .and_then(|ws| ws.window_list.get_mut(window_idx))
    else {
        return false;
    };
    window.geom.drag_origin = Some(window.geom.current);
    // Cursor feedback for the drag: river applies a WM-set shape while no
    // client has pointer focus, which is exactly during an op.
    if let Some(device) = state
        .seat(&seat)
        .and_then(|seat_state| seat_state.cursor_shape.as_ref())
    {
        let shape = match action {
            PointerAction::MoveWindow => Shape::Move,
            PointerAction::ResizeWindow => Shape::NwseResize,
        };
        device.set_shape(0, shape);
    }
    state.wm.status = status;
    true
}

/// The window itself asked to be moved or resized with the pointer (a
/// client-side titlebar drag, an xdg_toplevel.resize edge grip).
/// shortcut: resize ignores the requested edges and grows to the bottom right
/// like the pointer bindings do, upgrade when edge-aware resizing is wanted.
pub fn pointer_op_requested(
    state: &mut AppData,
    window: &RiverWindowV1,
    seat: &RiverSeatV1,
    action: PointerAction,
) {
    // Only a seat river handed us can own an operation: op_start_pointer is a
    // request on that seat, not on a global.
    if state.seat(seat).is_none() {
        return;
    }
    let Some(location) = state.wm.locate_window(window) else {
        return;
    };
    if !is_draggable(&state.wm, location) {
        return;
    }
    // The op acts on the focused window (op_action reads it), so focus follows
    // the request.
    focus_window(state, window);
    begin_op(
        state,
        location,
        Status::PointerAction {
            action,
            seat: seat.clone(),
        },
    );
}

/// The window asked to be moved or resized with a touch point.
pub fn touch_op_requested(
    state: &mut AppData,
    window: &RiverWindowV1,
    seat: &RiverSeatV1,
    touch_point: i32,
    action: PointerAction,
) {
    if state.seat(seat).is_none() {
        return;
    }
    let Some(location) = state.wm.locate_window(window) else {
        return;
    };
    if !is_draggable(&state.wm, location) {
        return;
    }
    focus_window(state, window);
    begin_op(
        state,
        location,
        Status::TouchAction {
            action,
            touch_point,
            seat: seat.clone(),
        },
    );
}
/// Rebuild pointer bindings from config (rill-ed setupPointerBindings), for
/// every seat: each one drives its own devices.
pub fn setup_pointer_bindings(state: &mut AppData) {
    // Cloned so the seat list can be borrowed mutably below.
    let qh = state.qh.clone();
    let config = state.wm.config.clone();
    for seat_state in &mut state.seats {
        for binding in seat_state.pointer_bindings.drain(..) {
            binding.proxy.destroy();
        }
        for binding in &config.pointer_bindings {
            let Ok(mods) = crate::keybinding::parse_modifiers(&binding.modifiers) else {
                crate::warn!(
                    "invalid modifiers {:?} in pointer binding",
                    binding.modifiers
                );
                continue;
            };
            let proxy =
                seat_state
                    .river_seat
                    .get_pointer_binding(binding.button.code(), mods, &qh, ());
            proxy.enable();
            seat_state.pointer_bindings.push(PointerBindingEntry {
                proxy,
                action: binding.action,
            });
        }
    }
}

fn pointer_binding_action(state: &AppData, proxy: &RiverPointerBindingV1) -> Option<PointerAction> {
    state.seats.iter().find_map(|seat_state| {
        seat_state
            .pointer_bindings
            .iter()
            .find(|b| &b.proxy == proxy)
            .map(|b| b.action)
    })
}

/// The seat that owns a pointer binding.
fn pointer_binding_seat(state: &AppData, proxy: &RiverPointerBindingV1) -> Option<RiverSeatV1> {
    state
        .seats
        .iter()
        .find(|seat_state| {
            seat_state
                .pointer_bindings
                .iter()
                .any(|b| &b.proxy == proxy)
        })
        .map(|seat_state| seat_state.river_seat.clone())
}

/// The seat is gone. river expects the window manager to destroy everything
/// derived from it before it hands the object name out again (its manageStart
/// asserts that the previous bindings are gone), and a stale seat proxy would
/// silently swallow focus requests. Other seats are untouched: a transient
/// seat going away must not take the physical one's bindings with it.
fn seat_removed(state: &mut AppData, seat: &RiverSeatV1) {
    let Some(idx) = state.seats.iter().position(|s| &s.river_seat == seat) else {
        return;
    };
    let seat_state = state.seats.remove(idx);
    for binding in seat_state.xkb_bindings {
        binding.proxy.destroy();
    }
    for binding in seat_state.pointer_bindings {
        binding.proxy.destroy();
    }
    if let Some(pointer) = seat_state.wl_pointer
        && pointer.version() >= 3
    {
        pointer.release();
    }
    if let Some(layer_shell_seat) = seat_state.layer_shell_seat {
        layer_shell_seat.destroy();
    }
    seat.destroy();
    // An operation cannot outlive the seat that owns it: river will not send
    // its deltas any more, and the next manage pass would ask a destroyed
    // proxy to start one.
    let owns_op = match &state.wm.status {
        Status::PointerAction { seat: op, .. } | Status::TouchAction { seat: op, .. } => op == seat,
        _ => false,
    };
    if owns_op {
        state.wm.status = Status::Layout;
    }
    // The surviving seats' caches are still valid, but the pass after a seat
    // comes or goes is the cheapest place to re-assert keyboard focus.
    state.wm.needs_refocus = true;
}

/// Focus a window wherever it lives, any output and any workspace: the
/// pointer/click path, the MRU actions and the control socket all enter here.
/// Follows the window to its workspace and remembers the one left behind as
/// `previous_workspace`, the same as the keybinding switches. Returns true if
/// focus actually changed.
pub(crate) fn focus_window(state: &mut AppData, window: &RiverWindowV1) -> bool {
    if state
        .wm
        .focused_window()
        .map(|w| w.river_window == *window)
        .unwrap_or(false)
    {
        return false;
    }
    let Some((output_idx, workspace_idx, window_idx)) = state.wm.locate_window(window) else {
        return false;
    };
    let previous = state.wm.current_ws_idx();
    state.wm.focused_output_idx = Some(output_idx);
    state.wm.outputs[output_idx].focused_workspace_idx = workspace_idx;
    state.wm.outputs[output_idx].workspace_list[workspace_idx].focused_window_idx =
        Some(window_idx);

    if let Some((prev_output_idx, prev_workspace_idx)) = previous
        && (prev_output_idx, prev_workspace_idx) != (output_idx, workspace_idx)
    {
        state.wm.previous_workspace = Some(crate::types::OverviewHome {
            output_idx: prev_output_idx,
            workspace_idx: prev_workspace_idx,
        });
    }
    true
}

pub fn layer_shell_seat_event(
    state: &mut AppData,
    seat: &RiverLayerShellSeatV1,
    event: <RiverLayerShellSeatV1 as Proxy>::Event,
) -> bool {
    use crate::river::river_layer_shell_seat_v1::Event;
    let Some(idx) = state.seat_index_by_layer_shell_seat(seat) else {
        return false;
    };
    match event {
        Event::FocusExclusive => {
            state.seats[idx].layer_shell_focus = LayerShellFocus::Exclusive;
            state.wm.status = Status::Layout;
            false
        }
        Event::FocusNonExclusive => {
            state.seats[idx].layer_shell_focus = LayerShellFocus::NonExclusive;
            state.wm.status = Status::Layout;
            false
        }
        Event::FocusNone => {
            state.seats[idx].layer_shell_focus = LayerShellFocus::None;
            // Exclusive layer-shell focus was revoked on this seat; invalidate
            // its stale focus cache so focus_window is re-issued.
            state.seats[idx].last_focused_window = None;
            state.wm.needs_refocus = true;
            state.wm.status = Status::Layout;
            true
        }
    }
}

/// Send the current geometry of the focused window for an in-progress pointer
/// or touch operation (rill-ed pointerAction, called at the start of every
/// manage sequence of the operation).
pub fn op_action(wm: &mut crate::wm::WindowManager) {
    let Some((output_idx, workspace_idx)) = wm.current_ws_idx() else {
        return;
    };
    let Some(window_idx) = wm
        .workspace(output_idx, workspace_idx)
        .and_then(|ws| ws.focused_window_idx)
    else {
        return;
    };
    let border_width = wm.config.border.width as i32;
    let workspace = wm.workspace_mut(output_idx, workspace_idx).unwrap();
    let WindowRef {
        river_window,
        river_node,
        geom,
    } = {
        let window = &mut workspace.window_list[window_idx];
        WindowRef {
            river_window: window.river_window.clone(),
            river_node: window.river_node.clone(),
            geom: &mut window.geom,
        }
    };

    river_window.set_clip_box(0, 0, 0, 0);
    // The op disabled output-edge clipping; forget the cache so the next
    // layout pass restores the box even when it is unchanged.
    geom.sent_clip = None;

    let border = if geom.is_fullscreen { 0 } else { border_width };
    river_window.propose_dimensions(
        (geom.current.width - 2 * border).max(0),
        (geom.current.height - 2 * border).max(0),
    );
    // The slot content clip follows the drag too, so a live resize cannot
    // expose the old content outside the new bounds.
    layout::common::place_content_clip(&river_window, geom, border);

    river_node.set_position(geom.current.x + border, geom.current.y + border);
}

struct WindowRef<'a> {
    river_window: crate::river::river_window_v1::RiverWindowV1,
    river_node: crate::river::river_node_v1::RiverNodeV1,
    geom: &'a mut crate::types::WindowGeom,
}

impl Dispatch<RiverSeatV1, ()> for AppData {
    fn event(
        state: &mut Self,
        seat: &RiverSeatV1,
        event: <RiverSeatV1 as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let _ = seat_event(state, seat, event);
    }
}

impl Dispatch<RiverPointerBindingV1, ()> for AppData {
    fn event(
        state: &mut Self,
        proxy: &RiverPointerBindingV1,
        event: <RiverPointerBindingV1 as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        _qh: &QueueHandle<Self>,
    ) {
        use crate::river::river_pointer_binding_v1::Event;
        let Event::Pressed = event else {
            return;
        };
        let Some(action) = pointer_binding_action(state, proxy) else {
            return;
        };
        // The drag belongs to the seat whose binding fired.
        let Some(seat) = pointer_binding_seat(state, proxy) else {
            return;
        };
        // Drag the focused window; begin_op rejects tiled and fullscreen ones.
        let Some(location) = state.wm.current_ws_idx().and_then(|(o, w)| {
            state
                .wm
                .workspace(o, w)?
                .focused_window_idx
                .map(|i| (o, w, i))
        }) else {
            return;
        };
        begin_op(state, location, Status::PointerAction { action, seat });
    }
}

impl Dispatch<RiverLayerShellSeatV1, ()> for AppData {
    fn event(
        state: &mut Self,
        proxy: &RiverLayerShellSeatV1,
        event: <RiverLayerShellSeatV1 as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let needs_manage = layer_shell_seat_event(state, proxy, event);
        if needs_manage {
            state.manage_dirty();
        }
    }
}
