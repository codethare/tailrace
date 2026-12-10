// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: 0BSD

//! In-process compositor harness: replays real river output hotplug event
//! streams over a socketpair against the actual dispatch code, so removal /
//! re-add sequences run the true `output_event` -> `layout::apply` manage
//! cycle. A panic or index-out-of-bounds here is the crash users hit on
//! HDMI unplug: the test fails instead.

use std::ffi::CString;
use std::os::fd::{OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use wayland_backend::protocol::{Argument, Message};
use wayland_backend::rs::client::Backend as ClientBackend;
use wayland_backend::rs::server::Backend as ServerBackend;
use wayland_backend::server::{
    ClientData, ClientId, GlobalHandler, GlobalId, ObjectData, ObjectId,
};

use wayland_client::{Connection, EventQueue, QueueHandle};

use crate::app::AppData;
use crate::wm::WindowManager;
use crate::{config, layout};

// Regenerate the interface descriptors locally: river.rs generates them in a
// private module, so the harness gets its own copies (wire format is defined
// by interface NAME, so separate statics are fine). Nested like river.rs so
// cross-XML references (river_output_v1 -> wl_surface etc.) resolve.
mod ifaces {
    pub mod rwm {
        pub use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("./protocol/river-window-management-v1.xml");
    }
    pub mod rxkb {
        use super::rwm::*;
        wayland_scanner::generate_interfaces!("./protocol/river-xkb-bindings-v1.xml");
    }
    pub mod rls {
        use super::rwm::*;
        wayland_scanner::generate_interfaces!("./protocol/river-layer-shell-v1.xml");
    }
    pub mod rws {
        use super::rwm::*;
        wayland_scanner::generate_interfaces!("./protocol/river-workspace-v1.xml");
    }
}
use ifaces::rls::*;
use ifaces::rwm::*;
use ifaces::rws::RIVER_WORKSPACE_MANAGER_V1_INTERFACE;
use ifaces::rxkb::*;
use wayland_protocols::wp::cursor_shape::v1::client::__interfaces::WP_CURSOR_SHAPE_MANAGER_V1_INTERFACE;

// ---------------------------------------------------------------------------
// Event opcodes (declaration order in the protocol XMLs; the client's
// Dispatch impls are generated from the same files).
// ---------------------------------------------------------------------------

// river_window_manager_v1 events
const EVT_MANAGE_START: u16 = 2;
const EVT_WINDOW: u16 = 6;
const EVT_OUTPUT: u16 = 7;
const EVT_SEAT: u16 = 8;
// river_output_v1 events
const EVT_OUT_REMOVED: u16 = 0;
const EVT_OUT_WL_OUTPUT: u16 = 1;
const EVT_OUT_POSITION: u16 = 2;
const EVT_OUT_DIMENSIONS: u16 = 3;
// river_window_v1 events (declaration order: closed=0, dimensions_hint=1,
// dimensions=2, app_id=3, ... fullscreen_requested=12, exit_fullscreen_requested=13,
// ... capture_sessions=18, touch_move_requested=19, touch_resize_requested=20)
const EVT_WIN_CLOSED: u16 = 0;
const EVT_WIN_DIMENSIONS_HINT: u16 = 1;
const EVT_WIN_DIMENSIONS: u16 = 2;
const EVT_WIN_APP_ID: u16 = 3;
const EVT_WIN_TITLE: u16 = 4;
const EVT_WIN_PARENT: u16 = 5;
const EVT_WIN_POINTER_MOVE_REQUESTED: u16 = 7;
const EVT_WIN_POINTER_RESIZE_REQUESTED: u16 = 8;
const EVT_WIN_FULLSCREEN_REQUESTED: u16 = 12;
const EVT_WIN_EXIT_FULLSCREEN_REQUESTED: u16 = 13;
const EVT_WIN_IDENTIFIER: u16 = 17;
const EVT_WIN_CAPTURE_SESSIONS: u16 = 18;
const EVT_WIN_TOUCH_MOVE_REQUESTED: u16 = 19;
const EVT_WIN_TOUCH_RESIZE_REQUESTED: u16 = 20;
// river_window_v1 requests (propose_dimensions=3, hide=4, show=5,
// set_capabilities=14, … set_clip_box=21, set_content_clip_box=22,
// set_dimension_bounds=23)
const REQ_WIN_PROPOSE_DIMENSIONS: u16 = 3;
const REQ_WIN_HIDE: u16 = 4;
const REQ_WIN_SHOW: u16 = 5;
const REQ_WIN_SET_CAPABILITIES: u16 = 14;
const REQ_WIN_SET_CLIP_BOX: u16 = 21;
/// Slot content clipping, origin always zero. Output-edge clipping stays on
/// set_clip_box, which river intersects with the border boxes.
const REQ_WIN_SET_CONTENT_CLIP_BOX: u16 = 22;
const REQ_WIN_SET_DIMENSION_BOUNDS: u16 = 23;
// river_window_v1 fullscreen requests (inform_maximized=15,
// inform_unmaximized=16, inform_fullscreen=17, inform_not_fullscreen=18,
// fullscreen=19, exit_fullscreen=20)
const REQ_WIN_INFORM_FULLSCREEN: u16 = 17;
const REQ_WIN_INFORM_NOT_FULLSCREEN: u16 = 18;
const REQ_WIN_FULLSCREEN: u16 = 19;
const REQ_WIN_EXIT_FULLSCREEN: u16 = 20;
// river_xkb_binding_v1 events (pressed=0, released=1) and requests
// (destroy=0, set_layout_override=1, enable=2, disable=3)
const EVT_XKB_BINDING_PRESSED: u16 = 0;
const REQ_XKB_SET_LAYOUT_OVERRIDE: u16 = 1;
const REQ_XKB_ENABLE: u16 = 2;
const REQ_XKB_DISABLE: u16 = 3;
// both river_xkb_binding_v1 and river_pointer_binding_v1 have destroy = 0
const REQ_BINDING_DESTROY: u16 = 0;
// river_node_v1 requests (destroy=0, set_position=1, place_top=2,
// place_bottom=3, place_above=4, place_below=5)
const REQ_NODE_PLACE_TOP: u16 = 2;
const REQ_NODE_PLACE_ABOVE: u16 = 4;
// river_seat_v1 events (removed=0, wl_seat=1, …)
const EVT_SEAT_REMOVED: u16 = 0;
// river_seat_v1 events (…, wl_seat=1)
const EVT_SEAT_WL_SEAT: u16 = 1;
// wl_seat events (capabilities=0, name=1)
const EVT_WL_SEAT_CAPABILITIES: u16 = 0;
// wp_cursor_shape_device_v1 requests (destroy=0, set_shape=1)
const REQ_CURSOR_SHAPE_SET_SHAPE: u16 = 1;
// Name the server backend assigns to the wl_seat global (creation order:
// wm=1, xkb=2, ls=3, wl_seat=4, cursor shape manager=5).
const GLOBAL_NAME_WL_SEAT: u32 = 4;
// river_window_manager_v1 events (…, session_locked=4, session_unlocked=5)
const EVT_SESSION_LOCKED: u16 = 4;
const EVT_SESSION_UNLOCKED: u16 = 5;
// river_window_manager_v1 requests (…, exit_session=6)
const REQ_WM_EXIT_SESSION: u16 = 6;
// river_seat_v1 requests (focus_window=1, clear_focus=3, op_start_pointer=4,
// op_end=5, get_pointer_binding=6, pointer_warp=8, op_start_touch=9)
const REQ_SEAT_DESTROY: u16 = 0;
const REQ_SEAT_FOCUS_WINDOW: u16 = 1;
const REQ_SEAT_CLEAR_FOCUS: u16 = 3;
const REQ_SEAT_OP_START_POINTER: u16 = 4;
const REQ_SEAT_OP_END: u16 = 5;
const REQ_SEAT_GET_POINTER_BINDING: u16 = 6;
const REQ_SEAT_POINTER_WARP: u16 = 8;
const REQ_SEAT_OP_START_TOUCH: u16 = 9;
// river_seat_v1 events (…, op_delta=6, op_release=7, pointer_position=8,
// op_delta_touch=9, op_release_touch=10, op_cancel_touch=11)
const EVT_SEAT_OP_DELTA: u16 = 6;
const EVT_SEAT_OP_RELEASE: u16 = 7;
const EVT_SEAT_OP_DELTA_TOUCH: u16 = 9;
const EVT_SEAT_OP_RELEASE_TOUCH: u16 = 10;
const EVT_SEAT_OP_CANCEL_TOUCH: u16 = 11;
// river_pointer_binding_v1 events (pressed=0, released=1)
const EVT_PTR_BINDING_PRESSED: u16 = 0;
// river_seat_v1 events (declaration order: removed=0, wl_seat=1,
// pointer_enter=2, pointer_leave=3, window_interaction=4)
const EVT_SEAT_POINTER_ENTER: u16 = 2;
// river_layer_shell_output_v1 events
const EVT_LSO_NON_EXCLUSIVE_AREA: u16 = 0;

// wl_output events (geometry=0, mode=1, done=2, scale=3)
const EVT_WL_OUTPUT_NAME: u16 = 4;
// river_workspace_manager_v1 requests (destroy=0, create_workspace_group=1)
const REQ_WSM_CREATE_GROUP: u16 = 1;
// river_workspace_group_v1 requests (destroy=0, set_capabilities=1,
// output_add=2, output_remove=3, create_workspace=4)
const REQ_WSG_DESTROY: u16 = 0;
const REQ_WSG_OUTPUT_ADD: u16 = 2;
const REQ_WSG_CREATE: u16 = 4;
// river_workspace_v1 requests (destroy=0, assign=1, set_name=2,
// set_coordinates=3, set_state=4, set_capabilities=5)
const REQ_WS_DESTROY: u16 = 0;
const REQ_WS_ASSIGN: u16 = 1;
const REQ_WS_SET_NAME: u16 = 2;
const REQ_WS_SET_COORDINATES: u16 = 3;
const REQ_WS_SET_STATE: u16 = 4;
const REQ_WS_SET_CAPABILITIES: u16 = 5;
// river_workspace_v1 events (activate_requested=0, deactivate_requested=1,
// assign_requested=2, remove_requested=3)
const EVT_WS_ACTIVATE: u16 = 0;
const EVT_WS_DEACTIVATE: u16 = 1;
const EVT_WS_ASSIGN: u16 = 2;
const EVT_WS_REMOVE: u16 = 3;
mod server;
mod session;

use server::{
    MiniServer, children_with_interface, content_clips, count_requests, fullscreen_requests,
    node_positions, pointer_binding_objects,
};
use session::{Session, build};

mod ctl;
mod cursor;
mod keybindings;
mod manage;
mod mru;
mod outputs;
mod overview;
mod pointer;
mod rules;
mod scratchpad;
mod seats;
mod windows;
mod workspace_protocol;
mod workspaces;
