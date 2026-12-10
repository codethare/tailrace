// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: 0BSD

//! Keybinding dispatch: every action smoke-tested for panics and index
//! consistency, plus semantic checks for the ones carrying real logic.
//! Only three actions had any end-to-end coverage before this.

use super::*;
use crate::actions::KeybindingAction;

fn every_action() -> Vec<KeybindingAction> {
    use KeybindingAction as A;
    vec![
        A::CloseWindow,
        A::ToggleFullscreen,
        A::ToggleMaximizeColumn,
        A::AdjustWindowWidth(0.1),
        A::SetWindowWidth(0.5),
        A::AdjustFloatingWindowSize(0.1),
        A::SetFloatingWindowHeight(0.5),
        A::FocusWindowLeft,
        A::FocusWindowOrOutputLeft,
        A::FocusWindowRight,
        A::FocusWindowOrOutputRight,
        A::FocusWindowPrevious,
        A::FocusWindowLast,
        A::CycleFocusNext,
        A::CycleFocusPrev,
        A::MaximizeWindowToEdges,
        A::ExpandColumnToAvailableWidth,
        A::CenterColumn,
        A::SwitchPresetColumnWidth,
        A::SwitchPresetColumnWidthBack,
        A::FocusWorkspaceName("chat".into()),
        A::MoveWindowToWorkspaceName("chat".into()),
        A::FocusOutputNext,
        A::FocusOutputPrevious,
        A::MoveWorkspaceToOutputLeft,
        A::MoveWorkspaceToOutputRight,
        A::MoveWorkspaceToOutputAbove,
        A::MoveWorkspaceToOutputBelow,
        A::MoveWindowLeft,
        A::MoveWindowRight,
        A::MoveFloatingWindowLeft,
        A::MoveFloatingWindowRight,
        A::MoveFloatingWindowUp,
        A::MoveFloatingWindowDown,
        A::MoveWindowLeftOrToOutputLeft,
        A::MoveWindowRightOrToOutputRight,
        A::ToggleWorkspaceFloating,
        A::ToggleStickyWindow,
        A::StashWindow,
        A::ToggleScratchpad,
        A::FocusWorkspaceAbove,
        A::FocusWorkspaceBelow,
        A::FocusWorkspaceOrOutputAbove,
        A::FocusWorkspaceOrOutputBelow,
        A::FocusWorkspacePrevious,
        A::FocusWorkspaceNumber(2),
        A::MoveWindowToWorkspaceAbove,
        A::MoveWindowToWorkspaceBelow,
        A::MoveWindowToWorkspaceOrOutputAbove,
        A::MoveWindowToWorkspaceOrOutputBelow,
        A::MoveWindowToWorkspaceNumber(2),
        A::FocusOutputLeft,
        A::FocusOutputRight,
        A::FocusOutputAbove,
        A::FocusOutputBelow,
        A::MoveWindowToOutputLeft,
        A::MoveWindowToOutputRight,
        A::MoveWindowToOutputAbove,
        A::MoveWindowToOutputBelow,
        A::Exit,
        A::ReloadConfig,
        A::EnterOverview,
        A::OverviewCancel,
        A::OverviewConfirm,
        A::OverviewNavUp,
        A::OverviewNavDown,
        A::OverviewNavLeft,
        A::OverviewNavRight,
        A::Spawn(vec!["/bin/true".into()]),
    ]
}

/// Output A with two windows, output B focused with one. ReloadConfig is
/// pointed at a file that cannot exist, so it behaves the same everywhere.
fn scene() -> (Session, MiniServer) {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "B", (1920, 0), (1920, 1080));
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);
    s.state.config_path = Some(std::path::PathBuf::from("/nonexistent/tailrace.toml"));
    // A declared name for the actions that refer to one.
    s.config_mut().workspace = vec![crate::types::WorkspaceName {
        name: "chat".into(),
        output: None,
    }];
    s.check_consistent();
    (s, sv)
}

fn focused_window(s: &Session) -> &crate::types::Window {
    s.state.wm.focused_window().expect("a window is focused")
}

/// Declare named workspaces and run the pass that creates them, so a test can
/// use stable identities instead of fixed positions.
fn declare_workspaces(s: &mut Session, sv: &mut MiniServer, names: &[&str]) {
    s.config_mut().workspace = names
        .iter()
        .map(|name| crate::types::WorkspaceName {
            name: (*name).into(),
            output: None,
        })
        .collect();
    crate::layout::update(&mut s.state.wm);
    s.manage(sv);
}

fn layout_binding(
    key: &str,
    layout_override: crate::types::LayoutOverride,
) -> crate::types::Keybinding {
    crate::types::Keybinding {
        key: key.into(),
        modifiers: vec!["mod4".into()],
        action: KeybindingAction::Exit,
        layout_override,
    }
}

/// Binding objects that have not been destroyed, in creation order. A rebuild
/// (new seat, reload) leaves the old objects in the server's child list.
fn live_bindings(server: &MiniServer) -> Vec<ObjectId> {
    children_with_interface(server, "river_xkb_binding_v1")
        .into_iter()
        .filter(|object| count_requests(server, object, REQ_BINDING_DESTROY) == 0)
        .collect()
}

fn binding_requests(server: &MiniServer, object: &ObjectId) -> Vec<(u16, String)> {
    server
        .requests_for(object)
        .into_iter()
        .map(|(_, op, args)| (op, args))
        .collect()
}

/// The override is not seat-specific configuration: a transient seat created
/// later for a remote session is rebuilt through the same path and must get
/// the same pin as the physical one.
#[test]
fn a_transient_seat_gets_the_same_layout_configuration() {
    use crate::types::LayoutOverride;
    let (mut s, mut sv) = build();
    s.config_mut().keybindings = vec![
        layout_binding("a", LayoutOverride::Inherit),
        layout_binding("b", LayoutOverride::Index(2)),
    ];
    s.config_mut().keybindings_layout_override = Some(1);
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    let first_seat_bindings = live_bindings(&sv);
    assert_eq!(first_seat_bindings.len(), 2);

    let transient = s.add_seat(&mut sv);
    s.manage(&mut sv);
    let global = sv.add_wl_seat_global();
    s.add_wl_seat_global(&mut sv, transient, global);
    s.manage(&mut sv);

    assert_eq!(s.state.seats.len(), 2);
    for object in &first_seat_bindings {
        assert_eq!(
            count_requests(&sv, object, REQ_BINDING_DESTROY),
            1,
            "the rebuild must not leave the first seat's old bindings alive"
        );
    }
    let bindings = live_bindings(&sv);
    assert_eq!(bindings.len(), 4, "two bindings on each of two seats");
    for (idx, object) in bindings.iter().enumerate() {
        let expected = if idx % 2 == 0 {
            vec![
                (REQ_XKB_SET_LAYOUT_OVERRIDE, "u1".into()),
                (REQ_XKB_ENABLE, String::new()),
            ]
        } else {
            vec![
                (REQ_XKB_SET_LAYOUT_OVERRIDE, "u2".into()),
                (REQ_XKB_ENABLE, String::new()),
            ]
        };
        assert_eq!(binding_requests(&sv, object), expected, "binding {idx}");
    }
    s.check_consistent();
}

/// A reload rebuilds the whole binding list, so a removed global leaves no
/// pinned object behind, and a failed parse keeps the running bindings (and
/// their overrides) untouched.
#[test]
fn reload_rebuilds_bindings_and_leaves_no_stale_pin() {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);

    let dir = std::env::temp_dir().join(format!(
        "tailrace-layout-override-reload-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    s.state.config_path = Some(path.clone());

    let pinned = "keybindings_layout_override = 1\n\n\
                  [[keybindings]]\nkey = \"a\"\nmodifiers = [\"mod4\"]\naction = \"exit\"\n\n\
                  [[keybindings]]\nkey = \"b\"\nmodifiers = [\"mod4\"]\naction = \"exit\"\n\
                  layout_override = \"disabled\"\n";
    std::fs::write(&path, pinned).unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);

    let pinned_bindings = live_bindings(&sv);
    assert_eq!(pinned_bindings.len(), 2);
    assert_eq!(s.state.wm.config.keybindings_layout_override, Some(1));
    assert_eq!(
        binding_requests(&sv, &pinned_bindings[0]),
        vec![
            (REQ_XKB_SET_LAYOUT_OVERRIDE, "u1".into()),
            (REQ_XKB_ENABLE, String::new()),
        ],
        "reload reapplies the global override"
    );
    assert_eq!(
        binding_requests(&sv, &pinned_bindings[1]),
        vec![(REQ_XKB_ENABLE, String::new())],
        "the per-binding disabled choice survives reload"
    );

    // A parse error keeps the running configuration, overrides included.
    std::fs::write(&path, "keybindings_layout_override = \"one\"\n").unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);
    assert_eq!(s.state.wm.config.keybindings_layout_override, Some(1));
    for (idx, object) in pinned_bindings.iter().enumerate() {
        assert_eq!(
            count_requests(&sv, object, REQ_BINDING_DESTROY),
            0,
            "a failed reload must not tear down the running bindings"
        );
        assert_eq!(
            binding_requests(&sv, object),
            if idx == 0 {
                vec![
                    (REQ_XKB_SET_LAYOUT_OVERRIDE, "u1".into()),
                    (REQ_XKB_ENABLE, String::new()),
                ]
            } else {
                vec![(REQ_XKB_ENABLE, String::new())]
            }
        );
    }

    // Removing the global destroys the pinned objects; the replacements must
    // not inherit the old override.
    std::fs::write(
        &path,
        "[[keybindings]]\nkey = \"a\"\nmodifiers = [\"mod4\"]\naction = \"exit\"\n",
    )
    .unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);
    for object in &pinned_bindings {
        assert_eq!(
            count_requests(&sv, object, REQ_BINDING_DESTROY),
            1,
            "the pinned binding object must be replaced"
        );
    }
    let unpinned = live_bindings(&sv);
    assert_eq!(unpinned.len(), 1);
    assert_eq!(
        binding_requests(&sv, &unpinned[0]),
        vec![(REQ_XKB_ENABLE, String::new())],
        "no stale pin survives the rebuild"
    );
    assert_eq!(s.state.wm.config.keybindings_layout_override, None);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// The override is part of a binding's initial configuration: sent after the
/// object exists and before `enable`, per binding and per seat. Inherit takes
/// the global index, disabled drops it, and an explicit index wins. An index
/// past the layout count is passed through unchanged; river/xkbcommon bring
/// it back into range.
#[test]
fn layout_override_is_sent_after_creation_and_before_enable() {
    use crate::types::LayoutOverride;
    let (mut s, mut sv) = build();
    s.config_mut().keybindings = vec![
        layout_binding("a", LayoutOverride::Inherit),
        layout_binding("b", LayoutOverride::Disabled),
        layout_binding("c", LayoutOverride::Index(99)),
    ];
    s.config_mut().keybindings_layout_override = Some(1);
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);

    let bindings = children_with_interface(&sv, "river_xkb_binding_v1");
    assert_eq!(bindings.len(), 3, "one binding object per config entry");
    let requests = |idx: usize| -> Vec<(u16, String)> {
        sv.requests_for(&bindings[idx])
            .into_iter()
            .map(|(_, op, args)| (op, args))
            .collect()
    };
    assert_eq!(
        requests(0),
        vec![
            (REQ_XKB_SET_LAYOUT_OVERRIDE, "u1".into()),
            (REQ_XKB_ENABLE, String::new()),
        ],
        "inherit uses the global index, configured before enable"
    );
    assert_eq!(
        requests(1),
        vec![(REQ_XKB_ENABLE, String::new())],
        "disabled suppresses the global override"
    );
    assert_eq!(
        requests(2),
        vec![
            (REQ_XKB_SET_LAYOUT_OVERRIDE, "u99".into()),
            (REQ_XKB_ENABLE, String::new()),
        ],
        "an explicit index overrides the global one, out of range included"
    );
    s.check_consistent();
}

/// No action may panic or leave an out-of-bounds focus index behind.
#[test]
fn every_action_keeps_the_state_consistent() {
    for action in every_action() {
        let (mut s, mut sv) = scene();
        crate::keybinding::dispatch_action(&mut s.state, &action);
        s.manage(&mut sv);
        s.check_consistent();
        // Some actions only finish on the next cycle (status retries).
        s.manage(&mut sv);
        s.check_consistent();
    }
}

#[test]
fn focus_workspace_number_and_previous() {
    let (mut s, mut sv) = scene();
    let output = s.state.wm.focused_output_idx.unwrap();
    assert_eq!(s.state.wm.outputs[output].focused_workspace_idx(), 0);

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(3));
    s.manage(&mut sv);
    assert_eq!(
        s.state.wm.outputs[output].focused_workspace_idx(),
        1,
        "a number past the list clamps to the trailing workspace"
    );
    let previous = s
        .state
        .wm
        .previous_workspace
        .expect("switching workspaces remembers the old one");
    assert_eq!(
        s.state.wm.locate_workspace(previous),
        Some((output, 0)),
        "the remembered workspace is the one just left"
    );

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspacePrevious);
    s.manage(&mut sv);
    assert_eq!(
        s.state.wm.outputs[output].focused_workspace_idx(),
        0,
        "FocusWorkspacePrevious returns to the pre-switch workspace"
    );
    s.check_consistent();
}

/// The previous workspace is remembered by identity, not by list position:
/// after the list is reordered, `FocusWorkspacePrevious` must return to the
/// same workspace, not to whatever now sits at the old index.
#[test]
fn previous_workspace_survives_a_workspace_reorder() {
    let (mut s, mut sv) = scene();
    declare_workspaces(&mut s, &mut sv, &["one", "two"]);

    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("two".into()),
    );
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("one".into()),
    );
    s.manage(&mut sv);

    let (target_output, target_idx) = s.state.wm.workspace_named("two").unwrap();
    let target = s.state.wm.outputs[target_output].workspace_list[target_idx].id;

    // A reorder moves the remembered named workspace to the front.
    s.state.wm.outputs[target_output]
        .workspace_list
        .rotate_left(target_idx);

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspacePrevious);
    s.manage(&mut sv);

    let focused = s.state.wm.outputs[target_output].focused_workspace_idx();
    assert_eq!(
        s.state.wm.outputs[target_output].workspace_list[focused].id, target,
        "FocusWorkspacePrevious must follow the remembered workspace, not its old index"
    );
    s.check_consistent();
}

#[test]
fn move_window_to_workspace_number_moves_it() {
    let (mut s, mut sv) = scene();
    // The scene focuses B; a preferred output keeps the named workspace there.
    s.config_mut().workspace = vec![crate::types::WorkspaceName {
        name: "two".into(),
        output: Some("B".into()),
    }];
    crate::layout::update(&mut s.state.wm);
    let (output, _) = s.state.wm.workspace_named("two").unwrap();
    assert_eq!(
        s.state.wm.outputs[output].workspace_list[0]
            .window_list
            .len(),
        1
    );

    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::MoveWindowToWorkspaceNumber(2),
    );
    s.manage(&mut sv);
    let (output, two_idx_now) = s.state.wm.workspace_named("two").unwrap();
    assert_eq!(
        s.state.wm.outputs[output].workspace_list[two_idx_now]
            .window_list
            .len(),
        1,
        "landed on the named workspace at position 2"
    );
    assert_eq!(
        s.state.wm.outputs[output].focused_workspace_idx(),
        two_idx_now,
        "focus followed the moved window"
    );
    s.check_consistent();
}

#[test]
fn focus_and_move_across_outputs() {
    let (mut s, mut sv) = scene();
    assert_eq!(s.state.wm.focused_output_idx, Some(1), "focus starts on B");

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusOutputLeft);
    s.manage(&mut sv);
    assert_eq!(s.state.wm.focused_output_idx, Some(0), "moved to A");

    // Move the focused window from A to the output on its right (B).
    let before_a = s.state.wm.outputs[0].workspace_list[0].window_list.len();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::MoveWindowToOutputRight);
    s.manage(&mut sv);
    assert_eq!(
        s.state.wm.outputs[0].workspace_list[0].window_list.len(),
        before_a - 1,
        "the window left output A"
    );
    assert!(
        s.state.wm.outputs[1]
            .workspace_list
            .iter()
            .any(|ws| !ws.window_list.is_empty()),
        "the window arrived on output B"
    );
    s.check_consistent();
}

#[test]
fn toggle_maximize_column_switches_proportion() {
    let (mut s, mut sv) = scene();
    let output = s.state.wm.focused_output_idx.unwrap();
    assert_eq!(focused_window(&s).geom.proportion, 0.5);

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleMaximizeColumn);
    s.manage(&mut sv);
    assert_eq!(
        s.state.wm.outputs[output].workspace_list[0].window_list[0]
            .geom
            .proportion,
        1.0
    );

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleMaximizeColumn);
    s.manage(&mut sv);
    assert_eq!(
        s.state.wm.outputs[output].workspace_list[0].window_list[0]
            .geom
            .proportion,
        0.5
    );
}

/// Four 0.5 columns on one output: positions settle to `[-1900, -945, 10,
/// 965]` with the focus on the rightmost window.
fn four_windows() -> (Session, MiniServer) {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    for _ in 0..4 {
        s.add_window(&mut sv);
        s.manage(&mut sv);
    }
    (s, sv)
}

fn window_x(s: &Session, idx: usize) -> i32 {
    s.state.wm.outputs[0].workspace_list[0].window_list[idx]
        .geom
        .current
        .x
}

fn window_rect(s: &Session, idx: usize) -> crate::types::Rectangle {
    s.state.wm.outputs[0].workspace_list[0].window_list[idx]
        .geom
        .current
}

/// Two windows with deliberately unequal widths that overflow the strip (so
/// `snap_to_edge` cannot shift it and hide a bad anchor), focus on the left
/// one.
fn two_unequal_windows() -> (Session, MiniServer) {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);
    // Widen the right window, then narrow the left one; focus ends on the
    // left window.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::SetWindowWidth(0.3));
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWindowLeft);
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::SetWindowWidth(0.4));
    s.manage(&mut sv);
    assert_eq!(
        s.state.wm.outputs[0].workspace_list[0].focused_window_idx,
        Some(0)
    );
    (s, sv)
}

/// Regression: moving the rightmost window left used to swap the list without
/// re-anchoring the strip, so the moved window stayed at its old (right) x
/// instead of taking the target column's x.
#[test]
fn moving_a_window_left_lands_it_on_the_adjacent_column() {
    let (mut s, mut sv) = four_windows();
    let ws = &s.state.wm.outputs[0].workspace_list[0];
    assert_eq!(ws.focused_window_idx, Some(3), "focus starts on the right");
    let target_x = window_x(&s, 2);

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::MoveWindowLeft);
    s.manage(&mut sv);

    let ws = &s.state.wm.outputs[0].workspace_list[0];
    assert_eq!(
        ws.focused_window_idx,
        Some(2),
        "focus follows the moved window"
    );
    assert_eq!(
        window_x(&s, 2),
        target_x,
        "the moved window must take the target column's place"
    );
    assert!(
        s.state.wm.outputs[0].workspace_list[0]
            .layout_anchor
            .is_none(),
        "the layout pass consumes the one-shot anchor"
    );
}

/// Regression, mirrored: moving the leftmost window right used to leave it at
/// its old x instead of taking the next column's x. The focus is first walked
/// to the left edge so the strip is clamped there and `snap_to_edge` cannot
/// hide the missing anchor by shifting the whole strip.
#[test]
fn moving_a_window_right_lands_it_on_the_adjacent_column() {
    let (mut s, mut sv) = four_windows();
    for _ in 0..3 {
        crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWindowLeft);
        s.manage(&mut sv);
    }
    assert_eq!(
        s.state.wm.outputs[0].workspace_list[0].focused_window_idx,
        Some(0)
    );
    let target_x = window_x(&s, 1);

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::MoveWindowRight);
    s.manage(&mut sv);

    let ws = &s.state.wm.outputs[0].workspace_list[0];
    assert_eq!(
        ws.focused_window_idx,
        Some(1),
        "focus follows the moved window"
    );
    assert_eq!(
        window_x(&s, 1),
        target_x,
        "the moved window must take the target column's place"
    );
    assert!(
        s.state.wm.outputs[0].workspace_list[0]
            .layout_anchor
            .is_none(),
        "the layout pass consumes the one-shot anchor"
    );
}

/// With unequal widths, moving a window right must keep the *target's right
/// edge*: the moved window takes the target slot's right boundary instead of
/// stretching past it.
#[test]
fn moving_an_unequal_width_window_right_keeps_the_target_right_edge() {
    let (mut s, mut sv) = two_unequal_windows();
    let moving = window_rect(&s, 0);
    let target = window_rect(&s, 1);
    let target_right = target.x + target.width;
    assert_ne!(moving.width, target.width, "sanity: unequal widths");

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::MoveWindowRight);
    s.manage(&mut sv);

    let ws = &s.state.wm.outputs[0].workspace_list[0];
    assert_eq!(
        ws.focused_window_idx,
        Some(1),
        "focus follows the moved window"
    );
    let moved = window_rect(&s, 1);
    assert_eq!(
        moved.width, moving.width,
        "the moved window keeps its own width"
    );
    assert_eq!(
        moved.x + moved.width,
        target_right,
        "the moved window's right edge must land on the target's right edge"
    );
}

/// Moving right-to-left with unequal widths pins the target's left edge.
#[test]
fn moving_an_unequal_width_window_left_keeps_the_target_left_edge() {
    let (mut s, mut sv) = two_unequal_windows();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWindowRight);
    s.manage(&mut sv);
    let moving = window_rect(&s, 1);
    let target = window_rect(&s, 0);
    assert_ne!(moving.width, target.width, "sanity: unequal widths");

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::MoveWindowLeft);
    s.manage(&mut sv);

    let ws = &s.state.wm.outputs[0].workspace_list[0];
    assert_eq!(
        ws.focused_window_idx,
        Some(0),
        "focus follows the moved window"
    );
    let moved = window_rect(&s, 0);
    assert_eq!(
        moved.width, moving.width,
        "the moved window keeps its own width"
    );
    assert_eq!(
        moved.x, target.x,
        "the moved window's left edge must land on the target's left edge"
    );
}

/// The anchor is one-shot. If a layout pass cannot use it (overview owns the
/// geometry, or the output has not received dimensions yet), it must still be
/// cleared so a later strip layout does not jump to a stale position.
#[test]
fn a_stale_layout_anchor_is_cleared_by_overview_and_zero_sized_outputs() {
    let (mut s, _sv) = four_windows();
    s.state.wm.outputs[0].workspace_list[0].layout_anchor = Some(123);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::EnterOverview);
    assert!(s.state.wm.overview_state.is_some(), "overview entered");
    assert!(
        s.state.wm.outputs[0].workspace_list[0]
            .layout_anchor
            .is_none(),
        "overview must clear the anchor"
    );

    let (mut s, _sv) = four_windows();
    s.state.wm.outputs[0].workspace_list[0].layout_anchor = Some(123);
    s.state.wm.outputs[0].rectangle.width = 0;
    crate::layout::update(&mut s.state.wm);
    assert!(
        s.state.wm.outputs[0].workspace_list[0]
            .layout_anchor
            .is_none(),
        "a zero-sized output must clear the anchor"
    );
}

#[test]
fn window_width_actions_change_the_proportion() {
    let (mut s, mut sv) = scene();
    let output = s.state.wm.focused_output_idx.unwrap();
    let before = focused_window(&s).geom.proportion;

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::AdjustWindowWidth(0.1));
    assert!(focused_window(&s).geom.proportion > before);

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::SetWindowWidth(0.5));
    s.manage(&mut sv);
    assert_eq!(
        s.state.wm.outputs[output].workspace_list[0].window_list[0]
            .geom
            .proportion,
        0.5
    );

    // Adjust saturates at the full column width instead of overflowing the
    // output; a programmatic Set is clamped for the same reason (the config
    // parser rejects it, but actions can be dispatched without a config).
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::AdjustWindowWidth(1.0));
    assert_eq!(focused_window(&s).geom.proportion, 1.0);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::AdjustWindowWidth(0.1));
    assert_eq!(focused_window(&s).geom.proportion, 1.0);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::SetWindowWidth(2.0));
    assert_eq!(focused_window(&s).geom.proportion, 1.0);

    // The lower bound is the minimum-width guard, not a zero proportion:
    // refusing an invisible column is better than storing one.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::SetWindowWidth(0.1));
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::AdjustWindowWidth(-1.0));
    assert_eq!(focused_window(&s).geom.proportion, 0.1);
}

/// A `fixed` preset wider than the output is capped at the widest column
/// instead of letting the slot overflow.
#[test]
fn a_fixed_preset_is_capped_at_the_output_width() {
    let (mut s, mut sv) = two_windows();
    s.config_mut().preset_column_widths = vec![
        crate::types::ColumnWidth::Fixed(4000),
        crate::types::ColumnWidth::Proportion(0.5),
    ];

    dispatch(&mut s, &mut sv, KeybindingAction::SwitchPresetColumnWidth);

    let geom = &focused_window(&s).geom;
    assert_eq!(geom.proportion, 1.0);
    assert_eq!(
        geom.current.width,
        1920 - 2 * s.state.wm.config.horizontal_gap
    );

    // The oversized fixed preset compares as the capped width, so the next
    // cycle reaches the preset after it instead of sticking on the same one.
    dispatch(&mut s, &mut sv, KeybindingAction::SwitchPresetColumnWidth);
    let proportion = focused_window(&s).geom.proportion;
    assert!(
        (proportion - 0.5).abs() < 0.01,
        "the next cycle reaches the 1/2 preset, got {proportion}"
    );
}

#[test]
fn floating_actions_move_and_resize_the_rest_rect() {
    let (mut s, mut sv) = scene();
    let output = s.state.wm.focused_output_idx.unwrap();
    let geom = |s: &Session| {
        s.state.wm.outputs[output].workspace_list[0].window_list[0]
            .geom
            .clone()
    };

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleWorkspaceFloating);
    s.manage(&mut sv);
    assert!(geom(&s).is_floating);

    let before = geom(&s);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::MoveFloatingWindowRight);
    assert!(
        geom(&s).floating.x > before.floating.x,
        "MoveFloatingWindowRight shifts the rest rect right"
    );

    let before = geom(&s);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::AdjustFloatingWindowSize(0.1),
    );
    assert!(
        geom(&s).floating.width > before.floating.width,
        "AdjustFloatingWindowSize grows the rest rect"
    );

    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::SetFloatingWindowHeight(0.5),
    );
    assert!(geom(&s).floating.height > 0);
    s.check_consistent();
}

/// `center_focused_window = "on_overflow"` compares against the focus of the
/// previous layout pass; the unit test in `scroller` only proves the
/// comparison itself. Two 0.5 windows fit on a 1920px output, so focusing to
/// one of them must not center; widening the other to 1.0 makes the pair
/// overflow, so focusing away from it must.
#[test]
fn on_overflow_centers_only_a_window_that_does_not_fit() {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    s.config_mut().center_focused_window = crate::types::CenterFocused::OnOverflow;

    s.add_window(&mut sv);
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);

    let rect = |s: &Session, idx: usize| {
        let geom = &s.state.wm.outputs[0].workspace_list[0].window_list[idx].geom;
        geom.current
    };
    let centered_x = |s: &Session, idx: usize| (1920 - rect(s, idx).width) / 2;

    // 0.5 + 0.5 fits: moving the focus left must not center.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWindowLeft);
    s.manage(&mut sv);
    assert_ne!(rect(&s, 0).x, centered_x(&s, 0), "the pair fits");

    // Widen the focused (left) window to 1.0, then focus right again: the pair
    // no longer fits, so the newly focused window is centered.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::SetWindowWidth(1.0));
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWindowRight);
    s.manage(&mut sv);
    assert_eq!(rect(&s, 1).x, centered_x(&s, 1), "the pair overflows");

    // A later pass that does not move the focus must leave it there: the
    // decision is latched, not re-taken.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::OverviewCancel);
    s.manage(&mut sv);
    assert_eq!(rect(&s, 1).x, centered_x(&s, 1), "still centered");
    s.check_consistent();
}

/// Sticky windows follow the focused workspace of their output (i3/kwm
/// style), so every switch path works without knowing about stickiness.
#[test]
fn sticky_window_follows_the_focused_workspace() {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    declare_workspaces(&mut s, &mut sv, &["work", "two", "three"]);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("work".into()),
    );
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);

    fn ws<'a>(s: &'a Session, name: &str) -> &'a crate::types::Workspace {
        let (output_idx, workspace_idx) = s.state.wm.workspace_named(name).unwrap();
        &s.state.wm.outputs[output_idx].workspace_list[workspace_idx]
    }

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleStickyWindow);
    s.manage(&mut sv);
    assert!(focused_window(&s).geom.is_sticky);

    // The focused window is sticky: switching to an empty named workspace
    // brings it along and keeps the focus on it.
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("two".into()),
    );
    s.manage(&mut sv);
    assert!(ws(&s, "work").window_list.is_empty(), "left work");
    assert_eq!(ws(&s, "two").window_list.len(), 1, "arrived on two");
    assert_eq!(ws(&s, "two").focused_window_idx, Some(0), "kept the focus");
    s.check_consistent();

    // Switching back to the now empty named workspace brings it home again.
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("work".into()),
    );
    s.manage(&mut sv);
    assert_eq!(ws(&s, "work").window_list.len(), 1, "returned to work");
    assert_eq!(ws(&s, "work").focused_window_idx, Some(0), "kept the focus");
    s.check_consistent();

    // A non-sticky window on work takes the focus; switching to the empty
    // named workspace three brings the sticky one along but leaves no focus.
    s.add_window(&mut sv);
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("three".into()),
    );
    s.manage(&mut sv);
    assert_eq!(
        ws(&s, "three").window_list.len(),
        1,
        "the sticky window followed"
    );
    assert_eq!(
        ws(&s, "three").focused_window_idx,
        None,
        "must not steal focus"
    );
    assert_eq!(
        ws(&s, "work").window_list.len(),
        1,
        "the other window stayed"
    );
    s.check_consistent();
}

/// Un-sticking leaves the window where it is (i3 behavior): it only follows
/// the focus while the mark is set.
#[test]
fn unsticking_leaves_the_window_in_place() {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    declare_workspaces(&mut s, &mut sv, &["work", "two", "three"]);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("work".into()),
    );
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);

    fn ws<'a>(s: &'a Session, name: &str) -> &'a crate::types::Workspace {
        let (output_idx, workspace_idx) = s.state.wm.workspace_named(name).unwrap();
        &s.state.wm.outputs[output_idx].workspace_list[workspace_idx]
    }

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleStickyWindow);
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("two".into()),
    );
    s.manage(&mut sv);
    assert_eq!(ws(&s, "two").window_list.len(), 1);

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleStickyWindow);
    s.manage(&mut sv);
    assert!(!focused_window(&s).geom.is_sticky);

    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("three".into()),
    );
    s.manage(&mut sv);
    assert_eq!(
        ws(&s, "two").window_list.len(),
        1,
        "the unmarked window stays on two"
    );
    assert!(
        ws(&s, "three").window_list.is_empty(),
        "the unmarked window does not follow"
    );
    s.check_consistent();
}

/// Two sticky windows on `work` plus a non-sticky one that holds the focus;
/// switching to the empty named workspace `two` pulls the two sticky windows
/// over without moving the focus with them. That leaves a workspace with
/// windows and no focused window — the state the direction keys must handle.
fn no_focus_workspace() -> (Session, MiniServer) {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    declare_workspaces(&mut s, &mut sv, &["work", "two"]);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("work".into()),
    );
    s.manage(&mut sv);
    for _ in 0..3 {
        s.add_window(&mut sv);
        s.manage(&mut sv);
    }
    // The first two are sticky, the third keeps the focus.
    for idx in 0..2 {
        let (output_idx, workspace_idx) = s.state.wm.workspace_named("work").unwrap();
        s.state.wm.outputs[output_idx].workspace_list[workspace_idx].focused_window_idx = Some(idx);
        crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleStickyWindow);
        s.manage(&mut sv);
    }
    {
        let (output_idx, workspace_idx) = s.state.wm.workspace_named("work").unwrap();
        s.state.wm.outputs[output_idx].workspace_list[workspace_idx].focused_window_idx = Some(2);
    }
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("two".into()),
    );
    s.manage(&mut sv);

    let (output_idx, workspace_idx) = s.state.wm.workspace_named("two").unwrap();
    assert_eq!(
        s.state.wm.outputs[output_idx].workspace_list[workspace_idx]
            .window_list
            .len(),
        2
    );
    assert_eq!(
        s.state.wm.outputs[output_idx].workspace_list[workspace_idx].focused_window_idx, None,
        "test setup must leave the workspace with no focus"
    );
    (s, sv)
}

/// A workspace with windows but no focus must be reachable from the keyboard:
/// each direction key enters the strip from the end it points at.
#[test]
fn direction_keys_enter_a_workspace_with_no_focus() {
    let focus = |s: &Session| {
        let (output_idx, workspace_idx) = s.state.wm.workspace_named("two").unwrap();
        s.state.wm.outputs[output_idx].workspace_list[workspace_idx].focused_window_idx
    };

    let (mut s, mut sv) = no_focus_workspace();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWindowLeft);
    s.manage(&mut sv);
    assert_eq!(focus(&s), Some(1), "Left enters from the right end");

    let (mut s, mut sv) = no_focus_workspace();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWindowRight);
    s.manage(&mut sv);
    assert_eq!(focus(&s), Some(0), "Right enters from the left end");

    // The output-aware variants enter the strip too, instead of looking for an
    // output to move to from a focus they do not have.
    let (mut s, mut sv) = no_focus_workspace();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWindowOrOutputLeft);
    s.manage(&mut sv);
    assert_eq!(focus(&s), Some(1));
    s.check_consistent();
}

/// One output with two 0.5 columns, the second window focused.
fn two_windows() -> (Session, MiniServer) {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);
    (s, sv)
}

fn dispatch(s: &mut Session, sv: &mut MiniServer, action: KeybindingAction) {
    crate::keybinding::dispatch_action(&mut s.state, &action);
    s.manage(sv);
}

#[test]
fn focus_window_previous_toggles_between_the_last_two() {
    let (mut s, mut sv) = two_windows();
    let focus = |s: &Session| s.state.wm.outputs[0].workspace_list[0].focused_window_idx;
    assert_eq!(focus(&s), Some(1));

    dispatch(&mut s, &mut sv, KeybindingAction::FocusWindowLeft);
    assert_eq!(focus(&s), Some(0));

    dispatch(&mut s, &mut sv, KeybindingAction::FocusWindowPrevious);
    assert_eq!(focus(&s), Some(1), "back to the window we came from");

    dispatch(&mut s, &mut sv, KeybindingAction::FocusWindowPrevious);
    assert_eq!(focus(&s), Some(0), "and back again");
    s.check_consistent();
}

/// The presets cycle through the defaults (1/3, 1/2, 2/3) and wrap around; the
/// back action walks the same list in reverse.
#[test]
fn switch_preset_column_width_cycles_the_presets() {
    let (mut s, mut sv) = two_windows();
    let proportion = |s: &Session| focused_window(s).geom.proportion;
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    assert!(close(proportion(&s), 0.5), "starts on the 1/2 preset");

    dispatch(&mut s, &mut sv, KeybindingAction::SwitchPresetColumnWidth);
    assert!(close(proportion(&s), 2.0 / 3.0));

    dispatch(&mut s, &mut sv, KeybindingAction::SwitchPresetColumnWidth);
    assert!(
        close(proportion(&s), 1.0 / 3.0),
        "wraps to the first preset"
    );

    dispatch(
        &mut s,
        &mut sv,
        KeybindingAction::SwitchPresetColumnWidthBack,
    );
    assert!(
        close(proportion(&s), 2.0 / 3.0),
        "back walks the list in reverse"
    );
}

/// A column that is on no preset goes to the next larger one, not to the first.
#[test]
fn switch_preset_column_width_from_an_off_preset_width() {
    let (mut s, mut sv) = two_windows();
    dispatch(&mut s, &mut sv, KeybindingAction::SetWindowWidth(0.4));

    dispatch(&mut s, &mut sv, KeybindingAction::SwitchPresetColumnWidth);
    let proportion = focused_window(&s).geom.proportion;
    assert!((proportion - 0.5).abs() < 0.01, "0.4 → the 1/2 preset");

    dispatch(&mut s, &mut sv, KeybindingAction::SetWindowWidth(0.4));
    dispatch(
        &mut s,
        &mut sv,
        KeybindingAction::SwitchPresetColumnWidthBack,
    );
    let proportion = focused_window(&s).geom.proportion;
    assert!(
        (proportion - 1.0 / 3.0).abs() < 0.01,
        "0.4 ← the 1/3 preset"
    );
}

#[test]
fn center_column_centers_the_focused_window() {
    let (mut s, mut sv) = two_windows();
    let geom = |s: &Session| focused_window(s).geom.current;
    assert_ne!(geom(&s).x, (1920 - geom(&s).width) / 2);

    dispatch(&mut s, &mut sv, KeybindingAction::CenterColumn);
    let g = geom(&s);
    assert_eq!(g.x, (1920 - g.width) / 2);
    assert_eq!(g.width, 946, "centering does not resize the column");

    // Moving the focus away drops the latch: the new window is not centered.
    dispatch(&mut s, &mut sv, KeybindingAction::FocusWindowLeft);
    let other = geom(&s);
    assert_ne!(other.x, (1920 - other.width) / 2);
}

#[test]
fn expand_column_to_available_width_fills_the_strip() {
    let (mut s, mut sv) = two_windows();
    // Two windows: the focused one already spans half the output.
    dispatch(
        &mut s,
        &mut sv,
        KeybindingAction::ExpandColumnToAvailableWidth,
    );
    let g = focused_window(&s).geom.current;
    assert_eq!(g.x + g.width, 1911, "reaches the output's right gap");
    s.check_consistent();
}

#[test]
fn maximize_window_to_edges_covers_the_workspace() {
    let (mut s, mut sv) = two_windows();
    let neighbour = s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .current;

    dispatch(&mut s, &mut sv, KeybindingAction::MaximizeWindowToEdges);
    let windows = &s.state.wm.outputs[0].workspace_list[0].window_list;
    assert_eq!(windows[1].geom.current.width, 1920, "fills the width");
    assert_eq!(windows[1].geom.current.height, 1080, "and the height");
    assert_eq!(
        windows[0].geom.current, neighbour,
        "the neighbour keeps its column"
    );
    assert_eq!(windows[1].geom.current.x, 0, "covers the workspace area");
}

#[test]
fn focus_output_next_and_previous_cycle_the_monitors() {
    let (mut s, mut sv) = scene();
    assert_eq!(s.state.wm.focused_output_idx, Some(1));

    dispatch(&mut s, &mut sv, KeybindingAction::FocusOutputNext);
    assert_eq!(s.state.wm.focused_output_idx, Some(0));
    dispatch(&mut s, &mut sv, KeybindingAction::FocusOutputNext);
    assert_eq!(s.state.wm.focused_output_idx, Some(1), "wraps around");
    dispatch(&mut s, &mut sv, KeybindingAction::FocusOutputPrevious);
    assert_eq!(s.state.wm.focused_output_idx, Some(0));
}

/// Moving a workspace to another output moves the whole object before the
/// target's tail and follows it with focus; the source keeps its own tail.
#[test]
fn move_workspace_to_output_moves_the_whole_workspace() {
    let (mut s, mut sv) = scene();
    let a_ws = s.state.wm.outputs[0].workspace_list[0].id;
    let b_ws = s.state.wm.outputs[1].workspace_list[0].id;
    let b_tail = s.state.wm.outputs[1].workspace_list[1].id;
    assert_eq!(s.state.wm.outputs[0].workspace_list[0].window_list.len(), 2);
    assert_eq!(s.state.wm.outputs[1].workspace_list[0].window_list.len(), 1);
    dispatch(&mut s, &mut sv, KeybindingAction::FocusOutputLeft);
    assert_eq!(s.state.wm.focused_output_idx, Some(0));

    dispatch(
        &mut s,
        &mut sv,
        KeybindingAction::MoveWorkspaceToOutputRight,
    );
    assert_eq!(
        s.state.wm.focused_output_idx,
        Some(1),
        "the workspace is followed to its new output"
    );
    assert_eq!(
        s.state.wm.outputs[1].focused_workspace, a_ws,
        "focus is on the moved workspace identity"
    );
    assert_eq!(
        s.state.wm.outputs[1]
            .workspace_list
            .iter()
            .map(|ws| ws.id)
            .collect::<Vec<_>>(),
        vec![b_ws, a_ws, b_tail],
        "the moved workspace sits before the target's tail; nothing else moved"
    );
    let moved = s.state.wm.outputs[1]
        .workspace_list
        .iter()
        .find(|ws| ws.id == a_ws)
        .unwrap();
    assert_eq!(moved.window_list.len(), 2, "windows travel with it");
    assert_eq!(moved.home_output.as_deref(), Some("B"));
    let source = &s.state.wm.outputs[0];
    assert!(
        source
            .workspace_list
            .iter()
            .all(|workspace| workspace.id != a_ws),
        "the moved workspace left the source"
    );
    assert!(
        crate::workspaces::tail_index(&source.workspace_list).is_some(),
        "the source keeps its own tail"
    );
    assert!(
        source
            .workspace_list
            .iter()
            .any(|workspace| workspace.id == source.focused_workspace),
        "the source still shows a live workspace"
    );
    s.check_consistent();
}

/// `focus_workspace_name` and `move_window_to_workspace_name` resolve through
/// `[[workspace]]`; the scene declares "chat".
#[test]
fn named_workspace_actions_resolve_the_name() {
    let (mut s, mut sv) = scene();
    dispatch(&mut s, &mut sv, KeybindingAction::FocusOutputLeft);
    let before = s.state.wm.outputs[0].workspace_list[0].window_list.len();

    dispatch(
        &mut s,
        &mut sv,
        KeybindingAction::MoveWindowToWorkspaceName("chat".into()),
    );
    let chat = s
        .state
        .wm
        .workspace_named("chat")
        .expect("the named workspace exists");
    assert_eq!(chat.0, 0);
    assert_eq!(
        s.state.wm.outputs[chat.0].workspace_list[chat.1]
            .window_list
            .len(),
        1,
        "the window landed on the named workspace"
    );
    assert_eq!(
        s.state.wm.outputs[0].workspace_list[0].window_list.len(),
        before - 1,
        "and left the focused one"
    );

    dispatch(
        &mut s,
        &mut sv,
        KeybindingAction::FocusWorkspaceName("chat".into()),
    );
    let chat = s.state.wm.workspace_named("chat").unwrap();
    assert_eq!(s.state.wm.outputs[0].focused_workspace_idx(), chat.1);
    s.check_consistent();
}
