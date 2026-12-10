// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Dispatch root: protocol globals, binding lists, and the window-manager
//! global event dispatch. The manage cycle itself is wired in main.rs.

use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::{Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::WpCursorShapeDeviceV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;

use crate::actions::{KeybindingAction, PointerAction};
use crate::river::river_layer_shell_seat_v1::RiverLayerShellSeatV1;
use crate::river::river_layer_shell_v1::RiverLayerShellV1;
use crate::river::river_pointer_binding_v1::RiverPointerBindingV1;
use crate::river::river_seat_v1::RiverSeatV1;
use crate::river::river_window_manager_v1::{self, RiverWindowManagerV1};
use crate::river::river_window_v1::RiverWindowV1;
use crate::river::river_xkb_binding_v1::RiverXkbBindingV1;
use crate::river::river_xkb_bindings_v1::RiverXkbBindingsV1;
use crate::river::zwlr_layer_shell_v1::ZwlrLayerShellV1;
use crate::river::zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1};
use crate::river::{
    RIVER_LAYER_SHELL_V1_INTERFACE, RIVER_WINDOW_MANAGER_V1_INTERFACE,
    RIVER_WORKSPACE_MANAGER_V1_INTERFACE, RIVER_XKB_BINDINGS_V1_INTERFACE,
};
use crate::types::{PendingWindow, Status};
use crate::wm::{LayerShellFocus, WindowManager};

pub struct XkbBinding {
    pub proxy: RiverXkbBindingV1,
    pub action: KeybindingAction,
}

pub struct PointerBindingEntry {
    pub proxy: RiverPointerBindingV1,
    pub action: PointerAction,
}

/// One river seat and everything derived from it: the proxies river handed us
/// for it, its bindings, and the focus it was last told about.
///
/// Seats come and go at runtime (ext-transient-seat-v1 on the compositor side
/// creates one per remote-desktop or VM session), so this state is kept per
/// seat and found by proxy identity — river's seat *names* are not unique at
/// creation time and change hands when a seat goes away.
pub struct SeatState {
    pub river_seat: RiverSeatV1,
    pub wl_seat: Option<WlSeat>,
    pub wl_pointer: Option<WlPointer>,
    pub cursor_shape: Option<WpCursorShapeDeviceV1>,
    pub layer_shell_seat: Option<RiverLayerShellSeatV1>,
    pub xkb_bindings: Vec<XkbBinding>,
    pub pointer_bindings: Vec<PointerBindingEntry>,
    /// Layer-shell keyboard focus on this seat.
    pub layer_shell_focus: LayerShellFocus,
    /// Last window we asked *this* seat to focus. Per seat, because river
    /// tracks keyboard focus per seat: one shared cache would starve every
    /// seat but the one that moved last. Kept to avoid redundant focus
    /// requests, which break input method clients (fcitx5).
    pub last_focused_window: Option<RiverWindowV1>,
}

impl SeatState {
    fn new(river_seat: RiverSeatV1) -> SeatState {
        SeatState {
            river_seat,
            wl_seat: None,
            wl_pointer: None,
            cursor_shape: None,
            layer_shell_seat: None,
            xkb_bindings: Vec::new(),
            pointer_bindings: Vec::new(),
            layer_shell_focus: LayerShellFocus::None,
            last_focused_window: None,
        }
    }
}

pub struct AppData {
    pub registry: WlRegistry,
    pub river_wm: Option<RiverWindowManagerV1>,
    pub river_xkb: Option<RiverXkbBindingsV1>,
    pub river_layer_shell: Option<RiverLayerShellV1>,
    /// Every seat river has handed out, in creation order.
    pub seats: Vec<SeatState>,
    /// Config file given with -c/--config, if any: used for reload too.
    pub config_path: Option<std::path::PathBuf>,
    /// The missing-seat warning is worth printing once, not on every manage.
    pub warned_missing_seat: bool,
    /// wl_seat version advertised by the registry, needed to bind it later
    /// from the river seat's `wl_seat` event (which only carries the name).
    pub wl_seat_version: u32,
    pub cursor_shape_manager: Option<WpCursorShapeManagerV1>,
    /// Globals the overflow card needs. All optional: without them the card is
    /// simply not shown.
    pub compositor: Option<WlCompositor>,
    pub shm: Option<WlShm>,
    pub wlr_layer_shell: Option<ZwlrLayerShellV1>,
    pub indicator: crate::indicator::Indicator,
    pub wm: WindowManager,
    /// Optional river-workspace-v1 projection. When the global is absent this
    /// stays empty and no workspace requests are sent.
    pub workspace_protocol: crate::workspace_protocol::WorkspaceProtocol,
    /// Queue handle, kept for creating child proxies (get_node, bindings...).
    pub qh: QueueHandle<AppData>,
}

impl AppData {
    /// Request a manage sequence, if the window-manager global is bound.
    pub fn manage_dirty(&self) {
        if let Some(river_wm) = &self.river_wm {
            river_wm.manage_dirty();
        }
    }

    pub fn seat(&self, river_seat: &RiverSeatV1) -> Option<&SeatState> {
        self.seats.iter().find(|s| &s.river_seat == river_seat)
    }

    pub fn seat_mut(&mut self, river_seat: &RiverSeatV1) -> Option<&mut SeatState> {
        self.seats.iter_mut().find(|s| &s.river_seat == river_seat)
    }

    pub fn seat_index_by_wl_seat(&self, wl_seat: &WlSeat) -> Option<usize> {
        self.seats
            .iter()
            .position(|s| s.wl_seat.as_ref() == Some(wl_seat))
    }

    pub fn seat_index_by_layer_shell_seat(&self, seat: &RiverLayerShellSeatV1) -> Option<usize> {
        self.seats
            .iter()
            .position(|s| s.layer_shell_seat.as_ref() == Some(seat))
    }

    pub fn add_seat(&mut self, river_seat: RiverSeatV1) -> &mut SeatState {
        self.seats.push(SeatState::new(river_seat));
        self.seats.last_mut().expect("just pushed")
    }
}

impl Dispatch<WlRegistry, ()> for AppData {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: <WlRegistry as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        qh: &QueueHandle<Self>,
    ) {
        use wayland_client::protocol::wl_registry::Event;
        let Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        crate::debug!("global {interface} v{version}");
        match interface.as_str() {
            "river_window_manager_v1" => {
                let required = RIVER_WINDOW_MANAGER_V1_INTERFACE.version;
                if version < required {
                    crate::error!("river_window_manager_v1 v{version}, need at least v{required}");
                    std::process::exit(1);
                }
                state.river_wm = Some(registry.bind(name, required, qh, ()));
            }
            "river_xkb_bindings_v1" => {
                let required = RIVER_XKB_BINDINGS_V1_INTERFACE.version;
                if version < required {
                    crate::error!("river_xkb_bindings_v1 v{version}, need at least v{required}");
                    std::process::exit(1);
                }
                state.river_xkb = Some(registry.bind(name, required, qh, ()));
            }
            "river_layer_shell_v1" => {
                let required = RIVER_LAYER_SHELL_V1_INTERFACE.version;
                if version < required {
                    crate::error!("river_layer_shell_v1 v{version}, need at least v{required}");
                    std::process::exit(1);
                }
                state.river_layer_shell = Some(registry.bind(name, required, qh, ()));
            }
            // Optional: exposes dynamic workspaces to ext-workspace-v1 clients.
            // Unlike the globals above, a missing or older global is not fatal:
            // tailrace simply stops projecting workspace state. Arriving after
            // startup, the first manage sequence backfills the current state.
            "river_workspace_manager_v1" => {
                let required = RIVER_WORKSPACE_MANAGER_V1_INTERFACE.version;
                if version < required {
                    crate::warn!(
                        "river_workspace_manager_v1 v{version}, need v{required}; workspace exposure disabled"
                    );
                } else {
                    state.workspace_protocol.manager = Some(registry.bind(name, required, qh, ()));
                    state.wm.status = Status::Layout;
                    state.manage_dirty();
                }
            }
            // Optional: only used for cursor feedback during pointer ops.
            "wl_seat" => state.wl_seat_version = version,
            "wp_cursor_shape_manager_v1" => {
                state.cursor_shape_manager = Some(registry.bind(name, 1, qh, ()));
            }
            // Optional: the overflow card. v4 gives damage_buffer in case it
            // is ever wanted; only v1 requests are used today.
            "wl_compositor" => {
                state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
            }
            "wl_shm" => {
                state.shm = Some(registry.bind(name, 1, qh, ()));
            }
            "zwlr_layer_shell_v1" => {
                state.wlr_layer_shell = Some(registry.bind(name, 1, qh, ()));
            }
            _ => {}
        }
    }
}

impl Dispatch<RiverWindowManagerV1, ()> for AppData {
    fn event(
        state: &mut Self,
        proxy: &RiverWindowManagerV1,
        event: <RiverWindowManagerV1 as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        qh: &QueueHandle<Self>,
    ) {
        use crate::river::river_window_manager_v1::Event;
        match event {
            Event::Unavailable => {
                crate::error!("another window manager is already running for this session");
                std::process::exit(1);
            }
            Event::Finished => {
                state.river_wm = None;
                state.wm.should_exit_loop = true;
            }
            Event::Window { id } => {
                state.wm.pending_windows.push(PendingWindow {
                    river_window: id,
                    initialized: false,
                    title: None,
                    app_id: None,
                    capture_sessions: 0,
                    bounds: crate::types::ContentBounds::default(),
                    has_parent: false,
                    identifier: None,
                });
                state.wm.status = Status::Layout;
            }
            Event::Output { id } => {
                crate::output::output_added(state, id, qh);
            }
            Event::Seat { id } => {
                state.add_seat(id.clone());
                crate::seat::seat_added(state, &id, qh);
                // Request binding setup via the flag: output/window events set
                // `status` directly, so assigning Status::SetupBindings here
                // loses the request whenever one of them lands before the next
                // manage sequence (no keybindings at all).
                state.wm.needs_setup_bindings = true;
            }
            Event::ManageStart => {
                manage(state);
                proxy.manage_finish();
            }
            Event::RenderStart => proxy.render_finish(),
            Event::SessionLocked => {
                state.wm.session_locked = true;
                // Save the focused window before lock so it can be restored
                // after unlock (KWM save/restore pattern).
                state.wm.lock_focus = state.wm.focused_window().map(|w| w.river_window.clone());
            }
            Event::SessionUnlocked => {
                state.wm.session_locked = false;
                // Restore focus to the window focused before lock, wherever
                // it currently lives.
                if let Some(locked) = &state.wm.lock_focus
                    && let Some((oi, wi, wi2)) = state.wm.locate_window(locked)
                {
                    state.wm.focused_output_idx = Some(oi);
                    state.wm.outputs[oi].set_focused_workspace_idx(wi);
                    state.wm.outputs[oi].workspace_list[wi].focused_window_idx = Some(wi2);
                }
                state.wm.lock_focus = None;
                for seat in &mut state.seats {
                    seat.layer_shell_focus = crate::wm::LayerShellFocus::None;
                    // The lock surface held keyboard focus on every seat;
                    // invalidate the stale caches so focus_window is re-issued.
                    seat.last_focused_window = None;
                }
                state.wm.needs_refocus = true;
                state.wm.status = Status::Layout;
                state.manage_dirty();
            }
        }
    }

    wayland_client::event_created_child!(AppData, RiverWindowManagerV1, [
        river_window_manager_v1::EVT_WINDOW_OPCODE => (RiverWindowV1, ()),
        river_window_manager_v1::EVT_OUTPUT_OPCODE => (crate::river::river_output_v1::RiverOutputV1, ()),
        river_window_manager_v1::EVT_SEAT_OPCODE => (RiverSeatV1, ())
    ]);
}

wayland_client::delegate_noop!(AppData: ignore RiverXkbBindingsV1);
wayland_client::delegate_noop!(AppData: ignore crate::river::river_node_v1::RiverNodeV1);
wayland_client::delegate_noop!(AppData: ignore RiverLayerShellV1);
wayland_client::delegate_noop!(AppData: ignore WlPointer);
wayland_client::delegate_noop!(AppData: ignore WpCursorShapeManagerV1);
wayland_client::delegate_noop!(AppData: ignore WpCursorShapeDeviceV1);
// Overflow card plumbing. The shm buffer and surface are written directly and
// no event of theirs is acted on; only the layer surface's configure/closed
// matter.
wayland_client::delegate_noop!(AppData: ignore WlCompositor);
wayland_client::delegate_noop!(AppData: ignore WlShm);
wayland_client::delegate_noop!(AppData: ignore wayland_client::protocol::wl_shm_pool::WlShmPool);
wayland_client::delegate_noop!(AppData: ignore wayland_client::protocol::wl_buffer::WlBuffer);
wayland_client::delegate_noop!(AppData: ignore wayland_client::protocol::wl_surface::WlSurface);
wayland_client::delegate_noop!(AppData: ignore wayland_client::protocol::wl_region::WlRegion);
wayland_client::delegate_noop!(AppData: ignore ZwlrLayerShellV1);

impl Dispatch<ZwlrLayerSurfaceV1, ()> for AppData {
    fn event(
        state: &mut Self,
        proxy: &ZwlrLayerSurfaceV1,
        event: <ZwlrLayerSurfaceV1 as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                crate::indicator::on_configure(state, proxy, serial);
            }
            zwlr_layer_surface_v1::Event::Closed => {
                crate::indicator::on_closed(state, proxy);
            }
        }
    }
}

impl Dispatch<WlSeat, ()> for AppData {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities { capabilities } = event else {
            return;
        };
        let WEnum::Value(capabilities) = capabilities else {
            return;
        };
        // The device belongs to the wl_seat's own river seat, so a transient
        // seat's pointer never replaces the physical one.
        let Some(idx) = state.seat_index_by_wl_seat(seat) else {
            return;
        };
        if capabilities.contains(wl_seat::Capability::Pointer) {
            if state.seats[idx].wl_pointer.is_none() {
                let pointer = seat.get_pointer(qh, ());
                let shape = state
                    .cursor_shape_manager
                    .as_ref()
                    .map(|manager| manager.get_pointer(&pointer, qh, ()));
                state.seats[idx].cursor_shape = shape;
                state.seats[idx].wl_pointer = Some(pointer);
            }
        } else if let Some(pointer) = state.seats[idx].wl_pointer.take() {
            if pointer.version() >= 3 {
                pointer.release();
            }
            state.seats[idx].cursor_shape = None;
        }
    }
}

/// The manage-cycle state machine (rill-ed main.zig `manage`), dispatched on
/// river_window_manager_v1.manage_start. No animation: layout passes commit
/// via snap_to_finish immediately.
pub fn manage(state: &mut AppData) {
    use crate::types::Status;

    if state.wm.focused_output_idx.is_none() {
        return;
    }
    if state.seats.is_empty() {
        if !state.warned_missing_seat {
            state.warned_missing_seat = true;
            crate::warn!("no seat yet, waiting for river_seat_v1");
        }
        return;
    }

    // Handled only once the prerequisites exist: the seat event sets this flag,
    // but manage returns early (dropping the request) while no output is
    // focused yet. A sequence that already owns the status keeps it: rebuilding
    // bindings mid-drag would abort the drag, and mid-overview would leave the
    // overview without its keys, so the flag waits for a free pass.
    if state.wm.needs_setup_bindings && matches!(state.wm.status, Status::Layout | Status::None) {
        state.wm.status = Status::SetupBindings;
        state.wm.needs_setup_bindings = false;
    }

    // Workspace-protocol requests are intents queued by the event handlers.
    // Apply them at the start of the sequence; a batch moves workspaces before
    // activating one, so move-then-activate has a defined result.
    //
    // A request that arrives during the overview or a pointer/touch action
    // would otherwise be consumed with no layout pass: focus and workspace
    // state change while the old pass's geometry and protocol projection stay
    // stale. End the overview first (the activation must win over its saved
    // focus), then settle the consumed intents below like any action.
    if state.workspace_protocol.has_pending() && state.wm.overview_state.is_some() {
        crate::overview::cancel(state);
    }
    let applied_intents =
        crate::workspace_protocol::apply_intents(&mut state.wm, &mut state.workspace_protocol);
    if applied_intents {
        // `layout::apply` only commits targets; `update` is what recomputes
        // offsets for the newly focused workspace and prunes/re-tails lists
        // after an assignment. Actions do this before requesting manage; an
        // intent has to do it here.
        crate::layout::update(&mut state.wm);
        // Setup-bindings and exit own their state machine; leave those alone
        // (the former moves to Layout itself, the latter is terminating).
        if !matches!(state.wm.status, Status::SetupBindings | Status::Exit) {
            state.wm.status = Status::Layout;
        }
    }

    match state.wm.status.clone() {
        Status::Layout => {
            crate::layout::apply(&mut state.wm, &mut state.seats);
            // Publish the settled workspace state inside the same manage
            // sequence; all protocol creation/updates/destruction happen here.
            crate::workspace_protocol::sync(&state.wm, &mut state.workspace_protocol, &state.qh);
            if state.wm.needs_refocus {
                // focus_window may have been ignored during exclusive focus;
                // stay in Layout so the next manage sequence retries focus.
                state.wm.needs_refocus = false;
                state.manage_dirty();
            } else {
                crate::layout::snap_to_finish(&mut state.wm);
                state.wm.status = Status::None;
            }
        }
        Status::Overview => {
            crate::overview::apply_borders(&mut state.wm, &mut state.seats);
            crate::layout::snap_to_finish(&mut state.wm);
            state.wm.status = Status::None;
        }
        Status::PointerAction { seat, .. } => {
            seat.op_start_pointer();
            crate::seat::op_action(&mut state.wm);
        }
        Status::TouchAction {
            seat, touch_point, ..
        } => {
            // river ignores a repeat request for a touch point that already has
            // an operation, so this is safe to re-issue on every delta event.
            seat.op_start_touch(touch_point);
            crate::seat::op_action(&mut state.wm);
        }
        Status::SetupBindings => {
            crate::keybinding::setup_keybindings(state);
            crate::seat::setup_pointer_bindings(state);
            state.wm.status = Status::Layout;
            state.manage_dirty();
        }
        Status::Exit => {
            if let Some(river_wm) = &state.river_wm {
                river_wm.exit_session();
            }
        }
        // Ignored by river where no operation is in progress, so every seat
        // can be told the sequence that owns an op is over.
        Status::None => {
            for seat in &state.seats {
                seat.river_seat.op_end();
            }
        }
    }
    crate::indicator::sync(state);
}
