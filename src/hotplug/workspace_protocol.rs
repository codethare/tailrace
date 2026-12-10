// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: 0BSD

//! river-workspace-v1 projection scenarios: manage-boundary requests, the
//! output detach/re-add lifecycle, activate/assign ordering and the optional
//! global's absence/backfill.

use super::*;
use crate::actions::KeybindingAction;
use crate::types::WorkspaceName;

/// One workspace creation as seen by the compositor: the group it was created
/// in, its object, and the raw request arguments.
#[derive(Clone, Debug)]
struct Export {
    group: ObjectId,
    object: ObjectId,
    args: String,
}

fn group_objects(server: &MiniServer) -> Vec<ObjectId> {
    children_with_interface(server, "river_workspace_group_v1")
}

/// Groups that have not been destroyed yet, in creation order.
fn live_groups(server: &MiniServer) -> Vec<ObjectId> {
    group_objects(server)
        .into_iter()
        .filter(|group| count_requests(server, group, REQ_WSG_DESTROY) == 0)
        .collect()
}

/// The live group whose `output_add` names `output`.
fn group_for_output(server: &MiniServer, output: &ObjectId) -> Option<ObjectId> {
    let wanted = format!("o{output:?}");
    live_groups(server).into_iter().find(|group| {
        server
            .requests_for(group)
            .into_iter()
            .any(|(_, opcode, args)| opcode == REQ_WSG_OUTPUT_ADD && args == wanted)
    })
}
/// Every `create_workspace` request paired with the object it created. The
/// request log and the child list are both in arrival order, so the pairing is
/// exact even after workspaces are destroyed and recreated.
fn exports(server: &MiniServer) -> Vec<Export> {
    let creations: Vec<(ObjectId, String)> = server
        .request_log
        .lock()
        .unwrap()
        .iter()
        .filter(|(object, opcode, _)| {
            *opcode == REQ_WSG_CREATE && object.interface().name == "river_workspace_group_v1"
        })
        .map(|(group, _, args)| (group.clone(), args.clone()))
        .collect();
    let objects = children_with_interface(server, "river_workspace_v1");
    assert_eq!(
        creations.len(),
        objects.len(),
        "every create_workspace request creates exactly one workspace object"
    );
    creations
        .into_iter()
        .zip(objects)
        .map(|((group, args), object)| Export {
            group,
            object,
            args,
        })
        .collect()
}

/// Live exports (their object was not destroyed) in a group, creation order.
fn live_exports(server: &MiniServer, group: &ObjectId) -> Vec<Export> {
    exports(server)
        .into_iter()
        .filter(|export| {
            &export.group == group && count_requests(server, &export.object, REQ_WS_DESTROY) == 0
        })
        .collect()
}

fn export_named(server: &MiniServer, group: &ObjectId, name: &str) -> Export {
    let suffix = format!(",s({name}),u9");
    live_exports(server, group)
        .into_iter()
        .find(|export| export.args.ends_with(&suffix))
        .unwrap_or_else(|| panic!("no live workspace named {name:?} in group {group:?}"))
}

/// The name the compositor currently knows for an object: the creation name
/// followed by every `set_name` update. Needed once a workspace's position
/// changes, because its creation arguments stay stale.
fn current_name(server: &MiniServer, export: &Export) -> String {
    let without_capabilities = export
        .args
        .rsplit_once(",u")
        .map(|(prefix, _)| prefix)
        .unwrap_or(&export.args);
    let mut name = without_capabilities
        .rsplit_once(",s(")
        .map(|(_, name)| name.trim_end_matches(')').to_string())
        .unwrap_or_default();
    for (_, opcode, args) in server.requests_for(&export.object) {
        if opcode == REQ_WS_SET_NAME {
            name = args
                .trim_start_matches("s(")
                .trim_end_matches(')')
                .to_string();
        }
    }
    name
}

fn export_currently_named(server: &MiniServer, group: &ObjectId, name: &str) -> Option<Export> {
    live_exports(server, group)
        .into_iter()
        .find(|export| current_name(server, export) == name)
}

fn workspace_requests(server: &MiniServer) -> usize {
    server
        .request_log
        .lock()
        .unwrap()
        .iter()
        .filter(|(object, _, _)| object.interface().name.starts_with("river_workspace"))
        .count()
}

fn total_requests(server: &MiniServer) -> usize {
    server.request_log.lock().unwrap().len()
}

fn workspace_requests_since(server: &MiniServer, mark: usize) -> usize {
    server
        .request_log
        .lock()
        .unwrap()
        .iter()
        .skip(mark)
        .filter(|(object, _, _)| object.interface().name.starts_with("river_workspace"))
        .count()
}

fn count_requests_since(server: &MiniServer, object: &ObjectId, opcode: u16, mark: usize) -> usize {
    server
        .request_log
        .lock()
        .unwrap()
        .iter()
        .skip(mark)
        .filter(|(log_object, log_opcode, _)| log_object == object && *log_opcode == opcode)
        .count()
}

fn last_set_state(server: &MiniServer, object: &ObjectId) -> Option<String> {
    server
        .requests_for(object)
        .into_iter()
        .rev()
        .find(|(_, opcode, _)| *opcode == REQ_WS_SET_STATE)
        .map(|(_, _, args)| args)
}

fn request_position(server: &MiniServer, object: &ObjectId, opcode: u16) -> Option<usize> {
    server
        .request_log
        .lock()
        .unwrap()
        .iter()
        .position(|(log_object, log_opcode, _)| log_object == object && *log_opcode == opcode)
}

fn coordinate_values(server: &MiniServer, object: &ObjectId) -> Option<Vec<u32>> {
    let args = server
        .requests_for(object)
        .into_iter()
        .rev()
        .find(|(_, opcode, _)| *opcode == REQ_WS_SET_COORDINATES)
        .map(|(_, _, args)| args)?;
    let bytes: Vec<u8> = args
        .trim_start_matches("a[")
        .trim_end_matches(']')
        .split(',')
        .map(|byte| byte.parse().unwrap())
        .collect();
    let (chunks, _) = bytes.as_chunks::<4>();
    Some(
        chunks
            .iter()
            .map(|chunk| u32::from_ne_bytes(*chunk))
            .collect(),
    )
}

fn workspace_name(name: &str) -> WorkspaceName {
    WorkspaceName {
        name: name.into(),
        output: None,
    }
}

fn export_scene() -> (Session, MiniServer, ObjectId) {
    let (mut s, mut sv) = build();
    manage_layout(&mut s, &mut sv);
    s.add_workspace_manager(&mut sv);
    let seat = s.add_seat(&mut sv);
    manage_layout(&mut s, &mut sv);
    (s, sv, seat)
}

/// Run a manage sequence to completion. Setup-bindings consumes the first
/// sequence after an output appears and requests another one, which the real
/// compositor would send; the harness sends it explicitly.
fn manage_layout(s: &mut Session, server: &mut MiniServer) {
    Session::manage(s, server);
    Session::manage(s, server);
}

#[test]
fn workspace_requests_stay_inside_manage_and_only_changed_values_are_sent() {
    let (mut s, mut sv, _seat) = export_scene();

    // The group is created inside the next manage sequence, not by the output
    // event that changed the state.
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    assert!(s.state.workspace_protocol.manager.is_some(), "global bound");
    assert!(
        live_groups(&sv).is_empty(),
        "no protocol object before the manage sequence"
    );
    manage_layout(&mut s, &mut sv);

    let output = sv.output_id("A");
    let group = group_for_output(&sv, &output).expect("one group for the output");
    assert_eq!(
        live_groups(&sv),
        vec![group.clone()],
        "one group per output"
    );
    assert!(
        group_objects(&sv).len() == 1,
        "the group was created inside a manage sequence"
    );
    let create = sv
        .request_log
        .lock()
        .unwrap()
        .iter()
        .find(|(object, opcode, _)| {
            object.interface().name == "river_workspace_manager_v1"
                && *opcode == REQ_WSM_CREATE_GROUP
        })
        .map(|(_, _, args)| args.clone())
        .expect("group created on the manager");
    assert!(
        create.ends_with(",u0"),
        "group capabilities are none, got {create:?}"
    );
    assert!(
        sv.requests_for(&group)
            .iter()
            .any(|(_, opcode, _)| *opcode == REQ_WSG_OUTPUT_ADD),
        "the group is associated with its output"
    );

    // A new output starts as a single empty tail: it is exported with a
    // position name, a null identifier and [0, position] coordinates.
    let tail = export_named(&sv, &group, "1");
    assert!(
        tail.args.contains(",s(null),s(1),u9"),
        "unnamed tail: null identifier, position name, activate|assign capabilities; got {:?}",
        tail.args
    );
    assert_eq!(coordinate_values(&sv, &tail.object), Some(vec![0, 0]));
    assert_eq!(
        count_requests(&sv, &tail.object, REQ_WS_SET_NAME),
        0,
        "the creation name is not published again"
    );
    assert_eq!(
        count_requests(&sv, &tail.object, REQ_WS_SET_COORDINATES),
        1,
        "coordinates are published once after creation"
    );
    assert_eq!(
        count_requests(&sv, &tail.object, REQ_WS_SET_STATE),
        1,
        "the focused tail is published as active"
    );
    assert_eq!(
        count_requests(&sv, &tail.object, REQ_WS_SET_CAPABILITIES),
        0,
        "capabilities are set at creation, not re-published"
    );

    // A stable manage publishes nothing.
    let mark = total_requests(&sv);
    manage_layout(&mut s, &mut sv);
    assert_eq!(
        workspace_requests_since(&sv, mark),
        0,
        "no changed fields, no requests"
    );

    // A window changes the internal lists but the protocol only sees it when
    // the next manage sequence runs.
    let mark = total_requests(&sv);
    s.add_window(&mut sv);
    assert_eq!(
        workspace_requests_since(&sv, mark),
        0,
        "workspace creation must not happen in the window event"
    );
    manage_layout(&mut s, &mut sv);
    let exports = live_exports(&sv, &group);
    assert_eq!(exports.len(), 2, "the used workspace plus a new tail");
    assert!(
        exports
            .iter()
            .any(|export| export.args.contains(",s(null),s(2),u9")),
        "the fresh tail is exported with its position name"
    );

    // A focus change is also published only from the manage sequence.
    let mark = total_requests(&sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(2));
    assert_eq!(
        workspace_requests_since(&sv, mark),
        0,
        "dispatching an action sends no workspace request"
    );
    manage_layout(&mut s, &mut sv);
    assert_eq!(
        count_requests_since(&sv, &group, REQ_WS_SET_NAME, mark),
        0,
        "no name changed"
    );
    let states: Vec<String> = sv
        .request_log
        .lock()
        .unwrap()
        .iter()
        .skip(mark)
        .filter(|(object, opcode, _)| {
            object.interface().name == "river_workspace_v1" && *opcode == REQ_WS_SET_STATE
        })
        .map(|(_, _, args)| args.clone())
        .collect();
    assert_eq!(states.len(), 2, "old active and new active workspace");
    assert!(states.contains(&"u0".to_string()) && states.contains(&"u1".to_string()));
}

#[test]
fn export_uses_names_coordinates_and_identifiers_and_unnaming_rebuilds() {
    let (mut s, mut sv, _seat) = export_scene();
    s.config_mut().workspace = vec![workspace_name("chat")];
    crate::layout::update(&mut s.state.wm);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    manage_layout(&mut s, &mut sv);

    let output = sv.output_id("A");
    let group = group_for_output(&sv, &output).unwrap_or_else(|| {
        panic!(
            "no group for output {output:?}; groups={:?}; log={:?}",
            group_objects(&sv),
            sv.request_log.lock().unwrap()
        )
    });
    let chat = export_named(&sv, &group, "chat");
    assert!(
        chat.args.contains(",s(chat),s(chat),u9"),
        "named workspace: identifier and name are the configured label; got {:?}",
        chat.args
    );
    assert_eq!(coordinate_values(&sv, &chat.object), Some(vec![0, 0]));
    let tail = export_named(&sv, &group, "2");
    assert!(tail.args.contains(",s(null),s(2),u9"));
    assert_eq!(coordinate_values(&sv, &tail.object), Some(vec![0, 1]));

    let path = std::env::temp_dir().join(format!(
        "tailrace-workspace-protocol-{}",
        std::process::id()
    ));
    s.state.config_path = Some(path.clone());
    std::fs::write(&path, "[[workspace]]\nname = \"chat\"\n").unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    manage_layout(&mut s, &mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("chat".into()),
    );
    manage_layout(&mut s, &mut sv);
    s.add_window(&mut sv);
    manage_layout(&mut s, &mut sv);
    let identity = s.state.wm.workspace_named("chat").unwrap();
    let internal_id = s.state.wm.outputs[identity.0].workspace_list[identity.1].id;
    let old_proxy = export_named(&sv, &group, "chat").object;

    // Removing the declaration un-names the workspace. It keeps its windows,
    // identity and position, so the protocol object must be rebuilt with a
    // null identifier instead of keeping the stale name.
    std::fs::write(&path, "").unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    manage_layout(&mut s, &mut sv);

    let survivor = s
        .state
        .wm
        .outputs
        .iter()
        .flat_map(|output| &output.workspace_list)
        .find(|workspace| workspace.id == internal_id)
        .expect("a workspace with windows survives un-naming");
    assert_eq!(survivor.name, None);
    assert_eq!(survivor.window_list.len(), 1);
    assert_eq!(
        count_requests(&sv, &old_proxy, REQ_WS_DESTROY),
        1,
        "the stale identifier object is destroyed"
    );
    let rebuilt = live_exports(&sv, &group)
        .into_iter()
        .find(|export| export.args.contains(",s(null),s(1),u9"))
        .expect("the un-named workspace is rebuilt with a null identifier");
    assert_ne!(rebuilt.object, old_proxy);
    assert_eq!(coordinate_values(&sv, &rebuilt.object), Some(vec![0, 0]));
    assert_eq!(
        count_requests(&sv, &rebuilt.object, REQ_WS_SET_STATE),
        1,
        "the rebuilt object republishes the active state"
    );

    let _ = std::fs::remove_file(&path);
}

#[test]
fn output_removal_assigns_survivors_before_destroying_the_old_group() {
    let (mut s, mut sv, _seat) = export_scene();
    let output_a = s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    manage_layout(&mut s, &mut sv);
    let output_b = s.add_output(&mut sv, "B", (1920, 0), (1920, 1080));
    manage_layout(&mut s, &mut sv);

    s.config_mut().workspace = vec![WorkspaceName {
        name: "browser".into(),
        output: Some("B".into()),
    }];
    crate::layout::update(&mut s.state.wm);
    manage_layout(&mut s, &mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("browser".into()),
    );
    manage_layout(&mut s, &mut sv);
    s.add_window(&mut sv);
    manage_layout(&mut s, &mut sv);

    let group_a = group_for_output(&sv, &output_a).unwrap();
    let group_b = group_for_output(&sv, &output_b).unwrap();
    let browser = export_named(&sv, &group_b, "browser").object;

    sv.clear_request_log();
    s.send(&mut sv, output_b.clone(), EVT_OUT_REMOVED, vec![]);
    manage_layout(&mut s, &mut sv);

    assert!(
        group_for_output(&sv, &output_b).is_none(),
        "the removed output's group is destroyed"
    );
    assert_eq!(
        live_groups(&sv).len(),
        1,
        "only the surviving output's group"
    );
    let assign = request_position(&sv, &browser, REQ_WS_ASSIGN).expect(
        "a surviving workspace proxy is assigned to the surviving group, not destroyed with the old one",
    );
    let destroy = request_position(&sv, &group_b, REQ_WSG_DESTROY).expect("old group destroyed");
    assert!(
        assign < destroy,
        "the workspace is assigned before the old group is destroyed"
    );
    assert!(
        sv.requests_for(&browser)
            .iter()
            .any(|(_, opcode, args)| *opcode == REQ_WS_ASSIGN && *args == format!("o{group_a:?}")),
        "the surviving workspace joins the surviving group"
    );
    assert_eq!(
        s.state
            .wm
            .workspace_named("browser")
            .map(|(output, _)| output),
        Some(0),
        "the workspace itself merged into the surviving output"
    );

    // Same-name return: the home workspaces are assigned back to the new
    // output's group, and the proxy object survives the round trip.
    let returned = s.add_output(&mut sv, "B", (1920, 0), (1920, 1080));
    manage_layout(&mut s, &mut sv);
    let group_b = group_for_output(&sv, &returned).expect("a group is created on return");
    assert!(
        sv.requests_for(&browser)
            .iter()
            .any(|(_, opcode, args)| *opcode == REQ_WS_ASSIGN && *args == format!("o{group_b:?}")),
        "the returning output takes its home workspace back"
    );
    assert_eq!(
        s.state
            .wm
            .workspace_named("browser")
            .map(|(output, _)| output),
        Some(1),
        "the named workspace is restored to its home output"
    );
    assert_eq!(
        count_requests(&sv, &browser, REQ_WS_DESTROY),
        0,
        "the workspace object was reused across the detach and return"
    );
}

#[test]
fn activate_and_assign_requests_have_defined_focus_semantics() {
    let (mut s, mut sv, seat) = export_scene();
    let output_a = s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    manage_layout(&mut s, &mut sv);
    let output_b = s.add_output(&mut sv, "B", (1920, 0), (1920, 1080));
    manage_layout(&mut s, &mut sv);
    let group_a = group_for_output(&sv, &output_a).unwrap();
    let group_b = group_for_output(&sv, &output_b).unwrap();

    // A window on each output, leaving each output with a used workspace and
    // a trailing empty workspace.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusOutputLeft);
    manage_layout(&mut s, &mut sv);
    s.add_window(&mut sv);
    manage_layout(&mut s, &mut sv);
    let moved_window = s.state.wm.outputs[0].focused_workspace;
    let moved_proxy = export_named(&sv, &group_a, "1").object;
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusOutputRight);
    manage_layout(&mut s, &mut sv);
    s.add_window(&mut sv);
    manage_layout(&mut s, &mut sv);
    let b_window_workspace = s.state.wm.outputs[1].focused_workspace;
    let tail_proxy = export_named(&sv, &group_b, "2").object;

    // Ignored requests: tailrace never grants deactivate or remove.
    let mark = total_requests(&sv);
    s.send(&mut sv, tail_proxy.clone(), EVT_WS_DEACTIVATE, vec![]);
    s.send(&mut sv, tail_proxy.clone(), EVT_WS_REMOVE, vec![]);
    manage_layout(&mut s, &mut sv);
    assert_eq!(
        s.state.wm.outputs[1].workspace_list.len(),
        2,
        "remove/deactivate requests are ignored"
    );
    assert_eq!(
        workspace_requests_since(&sv, mark),
        0,
        "ignored requests produce no workspace request"
    );

    // Assigning the tail is a no-op and sends no assign request.
    let mark = total_requests(&sv);
    s.send(
        &mut sv,
        tail_proxy.clone(),
        EVT_WS_ASSIGN,
        vec![Argument::Object(group_a.clone())],
    );
    manage_layout(&mut s, &mut sv);
    assert_eq!(
        count_requests_since(&sv, &tail_proxy, REQ_WS_ASSIGN, mark),
        0
    );
    assert_eq!(
        s.state.wm.outputs[1].workspace_list.len(),
        2,
        "the dedicated tail cannot leave its output"
    );

    // Focus A, then assign A's used workspace to B: the workspace moves but
    // global focus stays on A.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusOutputLeft);
    manage_layout(&mut s, &mut sv);
    s.send(
        &mut sv,
        moved_proxy.clone(),
        EVT_WS_ASSIGN,
        vec![Argument::Object(group_b.clone())],
    );
    manage_layout(&mut s, &mut sv);
    assert_eq!(
        s.state
            .wm
            .locate_workspace(moved_window)
            .map(|(output, _)| output),
        Some(1),
        "assign moves the workspace to the requested group's output"
    );
    assert_eq!(
        s.state.wm.focused_output_idx,
        Some(0),
        "assign does not change focus"
    );
    assert_eq!(
        s.state.wm.outputs[1].focused_workspace, b_window_workspace,
        "the target output keeps its own focused workspace"
    );

    // Activate the moved workspace: focus follows it and its remembered window
    // focus is restored, without a pointer warp.
    let mark = total_requests(&sv);
    s.send(&mut sv, moved_proxy.clone(), EVT_WS_ACTIVATE, vec![]);
    manage_layout(&mut s, &mut sv);
    assert_eq!(s.state.wm.focused_output_idx, Some(1));
    assert_eq!(s.state.wm.outputs[1].focused_workspace, moved_window);
    assert!(
        count_requests_since(&sv, &seat, REQ_SEAT_FOCUS_WINDOW, mark) >= 1,
        "activation restores the workspace's remembered window focus"
    );
    assert_eq!(
        count_requests_since(&sv, &seat, REQ_SEAT_POINTER_WARP, mark),
        0,
        "activation does not warp the pointer"
    );

    // A batch applies every assign before any activate. The activate is sent
    // first: processing arrival order would leave focus on A.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusOutputLeft);
    manage_layout(&mut s, &mut sv);
    s.add_window(&mut sv);
    manage_layout(&mut s, &mut sv);
    let batch_workspace = s.state.wm.outputs[0].focused_workspace;
    let batch_proxy = export_currently_named(&sv, &group_a, "1")
        .filter(|export| export.object != moved_proxy)
        .expect("the newly used workspace on A")
        .object;
    s.send(&mut sv, batch_proxy.clone(), EVT_WS_ACTIVATE, vec![]);
    s.send(
        &mut sv,
        batch_proxy.clone(),
        EVT_WS_ASSIGN,
        vec![Argument::Object(group_b.clone())],
    );
    manage_layout(&mut s, &mut sv);
    assert_eq!(
        s.state
            .wm
            .locate_workspace(batch_workspace)
            .map(|(output, _)| output),
        Some(1),
        "the assign ran even though the activate was sent first"
    );
    assert_eq!(
        s.state.wm.focused_output_idx,
        Some(1),
        "the activate then focuses the moved workspace's output"
    );
    assert_eq!(s.state.wm.outputs[1].focused_workspace, batch_workspace);
}

/// Setup for the intent-timing tests: one output with two used workspaces and
/// a tail, focused on the first. Returns (workspace 2 proxy, window on it).
fn two_used_workspaces(s: &mut Session, sv: &mut MiniServer) -> (ObjectId, ObjectId) {
    let output = s.add_output(sv, "A", (0, 0), (1920, 1080));
    manage_layout(s, sv);
    s.add_window(sv); // workspace 1
    manage_layout(s, sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(2));
    manage_layout(s, sv);
    let win = s.add_window(sv); // consumes the tail: workspace 2
    manage_layout(s, sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(1));
    manage_layout(s, sv);

    let group = group_for_output(sv, &output).expect("one group for A");
    let proxy = export_currently_named(sv, &group, "2")
        .expect("the used workspace is exported at position 2")
        .object;
    (proxy, win)
}

/// An activate intent changes focus/workspace identity, so it must run the
/// layout update that recomputes strip offsets (not only `layout::apply`),
/// then publish the settled active state in the same manage sequence.
#[test]
fn a_consumed_activate_recomputes_offsets_and_publishes_after_settle() {
    let (mut s, mut sv, _seat) = export_scene();
    let (proxy, win) = two_used_workspaces(&mut s, &mut sv);
    let on_screen_y = s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .current
        .y;
    let output_height = s.state.wm.outputs[0].rectangle.height;
    let before = s.state.wm.outputs[0].workspace_list[1].window_list[0]
        .geom
        .current;
    assert_eq!(
        before.y,
        on_screen_y + output_height,
        "setup: workspace 2 is stacked below the focused workspace"
    );

    s.send(&mut sv, proxy.clone(), EVT_WS_ACTIVATE, vec![]);
    manage_layout(&mut s, &mut sv);

    assert_eq!(s.state.wm.focused_output_idx, Some(0));
    assert_eq!(
        s.state.wm.outputs[0].workspace_list[1].window_list[0]
            .geom
            .current
            .y,
        on_screen_y,
        "activation must move the selected workspace on-screen"
    );
    assert_eq!(
        last_set_state(&sv, &proxy).as_deref(),
        Some("u1"),
        "the active state must be published after the layout pass settles"
    );
    let _ = win;
}

/// The overview owns the pass until it ends. An activate arriving meanwhile
/// must not be consumed with no layout pass: it ends the overview and settles
/// in the same manage sequence, then publishes.
#[test]
fn an_activate_during_overview_settles_and_publishes() {
    let (mut s, mut sv, _seat) = export_scene();
    let (proxy, _win) = two_used_workspaces(&mut s, &mut sv);
    let on_screen_y = s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .current
        .y;
    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::EnterOverview,
    );
    assert!(s.state.wm.overview_state.is_some(), "setup: overview open");

    s.send(&mut sv, proxy.clone(), EVT_WS_ACTIVATE, vec![]);
    manage_layout(&mut s, &mut sv);

    assert!(
        s.state.wm.overview_state.is_none(),
        "the activation must end the overview rather than be consumed inside it"
    );
    assert_eq!(
        s.state.wm.outputs[0].focused_workspace_idx(),
        1,
        "the activated workspace is focused"
    );
    assert_eq!(
        s.state.wm.outputs[0].workspace_list[1].window_list[0]
            .geom
            .current
            .y,
        on_screen_y,
        "the grid geometry must be replaced by the settled strip layout"
    );
    assert_eq!(
        last_set_state(&sv, &proxy).as_deref(),
        Some("u1"),
        "the active state must be published after the layout pass settles"
    );
}

/// A pointer action also owns the pass. An activate must end it, settle the
/// layout and publish instead of being consumed with no layout pass.
#[test]
fn an_activate_during_a_pointer_action_settles_and_publishes() {
    let (mut s, mut sv, _seat) = export_scene();
    let (proxy, _win) = two_used_workspaces(&mut s, &mut sv);
    let on_screen_y = s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .current
        .y;
    let seat = s.state.seats[0].river_seat.clone();
    s.state.wm.status = crate::types::Status::PointerAction {
        action: crate::actions::PointerAction::MoveWindow,
        seat,
    };

    s.send(&mut sv, proxy.clone(), EVT_WS_ACTIVATE, vec![]);
    manage_layout(&mut s, &mut sv);

    assert_eq!(
        s.state.wm.outputs[0].focused_workspace_idx(),
        1,
        "the activated workspace is focused"
    );
    assert_eq!(
        s.state.wm.outputs[0].workspace_list[1].window_list[0]
            .geom
            .current
            .y,
        on_screen_y,
        "the layout must settle after the intent"
    );
    assert_eq!(
        last_set_state(&sv, &proxy).as_deref(),
        Some("u1"),
        "the active state must be published after the layout pass settles"
    );
}

#[test]
fn without_the_global_nothing_is_sent_and_a_late_bind_backfills() {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    manage_layout(&mut s, &mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    manage_layout(&mut s, &mut sv);
    s.add_window(&mut sv);
    manage_layout(&mut s, &mut sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(2));
    manage_layout(&mut s, &mut sv);

    assert!(
        s.state.workspace_protocol.manager.is_none(),
        "the global was never advertised"
    );
    assert!(live_groups(&sv).is_empty());
    assert_eq!(
        workspace_requests(&sv),
        0,
        "without the global no workspace request may be sent"
    );

    // Late global arrival backfills the current state in the next manage.
    s.add_workspace_manager(&mut sv);
    assert!(
        s.state.workspace_protocol.manager.is_some(),
        "the optional global binds when advertised"
    );
    assert!(
        live_groups(&sv).is_empty(),
        "no protocol object before the backfill manage"
    );
    manage_layout(&mut s, &mut sv);
    let group = group_for_output(&sv, &sv.output_id("A")).expect("backfilled group");
    let exports = live_exports(&sv, &group);
    assert_eq!(
        exports.len(),
        s.state.wm.outputs[0].workspace_list.len(),
        "every workspace, including the tail, is exported"
    );
    assert_eq!(exports.len(), 2);
    assert!(
        exports
            .iter()
            .any(|export| export.args.contains(",s(null),s(1),u9"))
    );
    assert!(
        exports
            .iter()
            .any(|export| export.args.contains(",s(null),s(2),u9"))
    );
}
