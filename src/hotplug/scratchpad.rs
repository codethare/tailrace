// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: 0BSD

//! Scratchpad scenarios: hidden membership, show/retract, queue order and
//! rule-driven stashing. Assertions use the request log only; the harness does
//! not model rendering.

use super::*;
use crate::actions::KeybindingAction;
use crate::types::WindowRule;

fn setup() -> (Session, MiniServer) {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    s.manage(&mut sv);
    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);
    (s, sv)
}

fn stash(s: &mut Session, sv: &mut MiniServer) {
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::StashWindow);
    s.manage(sv);
}

fn toggle(s: &mut Session, sv: &mut MiniServer) {
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleScratchpad);
    s.manage(sv);
}

fn workspace_windows(s: &Session) -> usize {
    s.state.wm.outputs[0].workspace_list[0].window_list.len()
}

fn add_titled(s: &mut Session, sv: &mut MiniServer, title: &str) -> ObjectId {
    let win = s.add_pending_window(sv);
    s.send(
        sv,
        win.clone(),
        EVT_WIN_TITLE,
        vec![Argument::Str(Some(Box::new(CString::new(title).unwrap())))],
    );
    s.map_window(sv, &win);
    s.manage(sv);
    win
}

fn focused_title(s: &Session) -> Option<&str> {
    s.state.wm.focused_window()?.title.as_deref()
}

fn add_tagged(s: &mut Session, sv: &mut MiniServer, id: &str, title: &str) -> ObjectId {
    let win = s.add_pending_window(sv);
    for (opcode, value) in [(EVT_WIN_IDENTIFIER, id), (EVT_WIN_TITLE, title)] {
        s.send(
            sv,
            win.clone(),
            opcode,
            vec![Argument::Str(Some(Box::new(CString::new(value).unwrap())))],
        );
    }
    s.map_window(sv, &win);
    s.manage(sv);
    win
}

#[test]
fn stashing_removes_the_window_from_the_strip_and_hides_it() {
    let (mut s, mut sv) = setup();
    let win = s.add_window(&mut sv);
    s.manage(&mut sv);
    sv.clear_request_log();

    stash(&mut s, &mut sv);

    assert_eq!(
        workspace_windows(&s),
        0,
        "stashed window must leave the strip"
    );
    assert_eq!(s.state.wm.scratchpad.len(), 1, "hidden queue owns it");
    assert!(
        s.state.wm.scratchpad[0].is_scratchpad,
        "membership flag must be set"
    );
    assert_eq!(
        count_requests(&sv, &win, REQ_WIN_HIDE),
        1,
        "stash must hide the window: {:?}",
        sv.requests_for(&win)
    );
}

#[test]
fn toggle_shows_a_floating_window_and_retracts_it() {
    let (mut s, mut sv) = setup();
    let win = s.add_window(&mut sv);
    s.manage(&mut sv);
    stash(&mut s, &mut sv);
    sv.clear_request_log();

    toggle(&mut s, &mut sv);

    assert_eq!(
        workspace_windows(&s),
        1,
        "shown window returns to a workspace"
    );
    assert!(
        s.state.wm.outputs[0].workspace_list[0].window_list[0]
            .geom
            .is_floating,
        "shown scratchpad window is floating"
    );
    assert_eq!(
        count_requests(&sv, &win, REQ_WIN_SHOW),
        1,
        "show must be requested: {:?}",
        sv.requests_for(&win)
    );

    sv.clear_request_log();
    toggle(&mut s, &mut sv);
    assert_eq!(workspace_windows(&s), 0, "second toggle retracts it");
    assert_eq!(s.state.wm.scratchpad.len(), 1);
    assert_eq!(count_requests(&sv, &win, REQ_WIN_HIDE), 1);
}

#[test]
fn showing_over_a_tiled_window_requests_show_and_a_visible_rect() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "tiled");
    let scratch = add_titled(&mut s, &mut sv, "scratch");
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::StashWindow);
    sv.clear_request_log();

    toggle(&mut s, &mut sv);
    assert_eq!(
        count_requests(&sv, &scratch, REQ_WIN_SHOW),
        1,
        "toggle over a tiled window must show the scratchpad: {:?}",
        sv.requests_for(&scratch)
    );
    assert_eq!(
        count_requests(&sv, &scratch, REQ_WIN_HIDE),
        0,
        "the shown scratchpad must not be hidden again: {:?}",
        sv.requests_for(&scratch)
    );

    let non_exclusive = s.state.wm.outputs[0].non_exclusive;
    let current = s.state.wm.outputs[0].workspace_list[0]
        .window_list
        .iter()
        .find(|window| window.is_scratchpad)
        .expect("toggle must put the scratchpad on the workspace")
        .geom
        .current;
    assert!(
        current.x >= non_exclusive.x
            && current.y >= non_exclusive.y
            && current.x + current.width <= non_exclusive.x + non_exclusive.width
            && current.y + current.height <= non_exclusive.y + non_exclusive.height,
        "shown rect {current:?} must be inside {non_exclusive:?}"
    );

    let proposed: Vec<(i32, i32)> = sv
        .requests_for(&scratch)
        .into_iter()
        .filter(|(_, opcode, _)| *opcode == REQ_WIN_PROPOSE_DIMENSIONS)
        .map(|(_, _, args)| {
            let values: Vec<i32> = args
                .split(',')
                .map(|value| value.trim_start_matches('i').parse().unwrap())
                .collect();
            (values[0], values[1])
        })
        .collect();
    let last = *proposed.last().expect("show must propose dimensions");
    assert!(
        last.0 <= non_exclusive.width && last.1 <= non_exclusive.height,
        "proposed size {last:?} must fit {non_exclusive:?}"
    );
}

#[test]
fn showing_over_a_tiled_neighbor_after_a_separate_stash_cycle() {
    let (mut s, mut sv) = setup();
    let _tiled = add_titled(&mut s, &mut sv, "tiled");
    let scratch = add_titled(&mut s, &mut sv, "scratch");
    stash(&mut s, &mut sv);
    sv.clear_request_log();

    toggle(&mut s, &mut sv);

    let requests = sv.requests_for(&scratch);

    let workspace = &s.state.wm.outputs[0].workspace_list[0];
    let shown = workspace
        .window_list
        .iter()
        .find(|window| window.is_scratchpad);
    let back_in_workspace = shown.is_some();
    let is_floating = shown.is_some_and(|window| window.geom.is_floating);
    let show_count = count_requests(&sv, &scratch, REQ_WIN_SHOW);
    let show_idx = requests
        .iter()
        .position(|(_, opcode, _)| *opcode == REQ_WIN_SHOW);
    let hide_after_show = show_idx.is_some_and(|idx| {
        requests[idx + 1..]
            .iter()
            .any(|(_, opcode, _)| *opcode == REQ_WIN_HIDE)
    });

    assert!(
        back_in_workspace && is_floating,
        "scratchpad must return to the workspace as a floating window"
    );
    assert_eq!(
        show_count, 1,
        "the shown scratchpad must receive one show: {requests:?}"
    );
    assert!(
        !hide_after_show,
        "the shown scratchpad must not be hidden after show: {requests:?}"
    );
}

#[test]
fn showing_a_stashed_float_over_a_tiled_neighbor_resends_visibility() {
    let (mut s, mut sv) = setup();
    let _tiled = add_titled(&mut s, &mut sv, "tiled");
    let scratch = add_titled(&mut s, &mut sv, "scratch");
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleWorkspaceFloating);
    s.manage(&mut sv);
    stash(&mut s, &mut sv);
    sv.clear_request_log();

    toggle(&mut s, &mut sv);

    let requests = sv.requests_for(&scratch);
    let workspace = &s.state.wm.outputs[0].workspace_list[0];
    let shown = workspace
        .window_list
        .iter()
        .find(|window| window.is_scratchpad);
    let back_in_workspace = shown.is_some();
    let is_floating = shown.is_some_and(|window| window.geom.is_floating);
    let show_count = count_requests(&sv, &scratch, REQ_WIN_SHOW);
    let show_idx = requests
        .iter()
        .position(|(_, opcode, _)| *opcode == REQ_WIN_SHOW);
    let hide_after_show = show_idx.is_some_and(|idx| {
        requests[idx + 1..]
            .iter()
            .any(|(_, opcode, _)| *opcode == REQ_WIN_HIDE)
    });

    assert!(
        back_in_workspace && is_floating,
        "scratchpad must return to the workspace as a floating window"
    );
    assert_eq!(
        show_count, 1,
        "the shown scratchpad must receive one show: {requests:?}"
    );
    assert!(
        !hide_after_show,
        "the shown scratchpad must not be hidden after show: {requests:?}"
    );
}

#[test]
fn repeated_cycles_visit_every_stashed_window() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "first");
    stash(&mut s, &mut sv);
    add_titled(&mut s, &mut sv, "second");
    stash(&mut s, &mut sv);
    assert_eq!(s.state.wm.scratchpad.len(), 2);

    toggle(&mut s, &mut sv);
    assert_eq!(focused_title(&s), Some("second"));
    toggle(&mut s, &mut sv);
    toggle(&mut s, &mut sv);
    assert_eq!(focused_title(&s), Some("first"));
}

#[test]
fn stashing_another_window_does_not_replace_the_shown_one() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "first");
    stash(&mut s, &mut sv);
    toggle(&mut s, &mut sv);

    add_titled(&mut s, &mut sv, "second");
    stash(&mut s, &mut sv);

    assert_eq!(
        focused_title(&s),
        Some("first"),
        "the shown scratchpad window keeps focus"
    );
    assert_eq!(
        s.state.wm.scratchpad.len(),
        1,
        "new window is queued hidden"
    );
}

#[test]
fn a_scratchpad_rule_hides_at_map_without_focus() {
    let (mut s, mut sv) = setup();
    s.config_mut().window_rules.push(WindowRule {
        app_id: Some("scratch".into()),
        scratchpad: true,
        ..WindowRule::default()
    });
    let win = s.add_pending_window(&mut sv);
    s.send(
        &mut sv,
        win.clone(),
        EVT_WIN_APP_ID,
        vec![Argument::Str(Some(Box::new(
            CString::new("scratch").unwrap(),
        )))],
    );
    s.map_window(&mut sv, &win);
    s.manage(&mut sv);

    assert_eq!(
        workspace_windows(&s),
        0,
        "rule-stashed window has no strip slot"
    );
    assert_eq!(s.state.wm.scratchpad.len(), 1);
    assert!(
        s.state.wm.outputs[0].workspace_list[0]
            .focused_window_idx
            .is_none(),
        "rule stashing must not take focus"
    );
    assert_eq!(
        count_requests(&sv, &win, REQ_WIN_HIDE),
        1,
        "rule-stashed window must be hidden before it can flash"
    );
}

#[test]
fn retract_restores_the_prior_focus_when_it_still_exists() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "first");
    add_titled(&mut s, &mut sv, "second");
    stash(&mut s, &mut sv);
    assert_eq!(focused_title(&s), Some("first"));

    toggle(&mut s, &mut sv);
    assert_eq!(focused_title(&s), Some("second"));
    toggle(&mut s, &mut sv);
    assert_eq!(focused_title(&s), Some("first"));
}

#[test]
fn mru_drops_a_stashed_window_and_promotes_it_on_show() {
    let (mut s, mut sv) = setup();
    add_tagged(&mut s, &mut sv, "id-a", "a");
    assert_eq!(s.state.wm.mru, vec!["id-a"]);
    stash(&mut s, &mut sv);
    assert!(s.state.wm.mru.is_empty(), "stashed window leaves MRU");

    toggle(&mut s, &mut sv);
    assert_eq!(s.state.wm.mru.first().map(String::as_str), Some("id-a"));
    toggle(&mut s, &mut sv);
    assert!(
        s.state.wm.mru.is_empty(),
        "retracted window leaves MRU again"
    );
}

#[test]
fn ctl_lists_hidden_scratchpad_windows_and_focus_shows_the_requested_one() {
    let (mut s, mut sv) = setup();
    add_tagged(&mut s, &mut sv, "id-first", "first");
    add_tagged(&mut s, &mut sv, "id-second", "second");
    stash(&mut s, &mut sv);
    stash(&mut s, &mut sv);

    let reply = crate::ctl::handle_line(&mut s.state, "windows");
    let lines: Vec<Vec<&str>> = reply
        .lines()
        .map(|line| line.split('\t').collect())
        .collect();
    assert_eq!(lines.len(), 2);
    for line in &lines {
        assert_eq!(line[3], "-", "hidden scratchpad has no output/workspace");
        assert!(line[4].contains("scratchpad"));
    }

    assert_eq!(
        crate::ctl::handle_line(&mut s.state, "focus id-first"),
        "ok\n"
    );
    s.manage(&mut sv);
    assert_eq!(focused_title(&s), Some("first"));
    assert_eq!(workspace_windows(&s), 1);
}

#[test]
fn overview_includes_the_shown_scratchpad_but_not_the_hidden_pool() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "first");
    add_titled(&mut s, &mut sv, "second");
    stash(&mut s, &mut sv);
    stash(&mut s, &mut sv);
    toggle(&mut s, &mut sv);

    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::EnterOverview,
    );
    s.manage(&mut sv);
    let count = s
        .state
        .wm
        .overview_state
        .as_ref()
        .expect("overview entered")
        .entries
        .len();
    assert_eq!(count, 1, "only the shown scratchpad window is in overview");
}

#[test]
fn output_removal_retracts_a_shown_scratchpad_and_keeps_it() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "only");
    stash(&mut s, &mut sv);
    toggle(&mut s, &mut sv);
    let out = sv.output_id("A");
    s.send(&mut sv, out, EVT_OUT_REMOVED, vec![]);
    s.manage(&mut sv);

    assert!(s.state.wm.outputs.is_empty());
    assert_eq!(
        s.state.wm.scratchpad.len(),
        1,
        "window survived in the pool"
    );
    assert!(s.state.wm.scratchpad[0].is_scratchpad);
    // No output: Show must be a no-op and must not lose the queue entry.
    toggle(&mut s, &mut sv);
    assert_eq!(s.state.wm.scratchpad.len(), 1);
}

#[test]
fn hidden_events_update_state_and_ignore_fullscreen() {
    let (mut s, mut sv) = setup();
    let win = add_titled(&mut s, &mut sv, "old");
    stash(&mut s, &mut sv);

    s.send(
        &mut sv,
        win.clone(),
        EVT_WIN_TITLE,
        vec![Argument::Str(Some(Box::new(CString::new("new").unwrap())))],
    );
    s.send(
        &mut sv,
        win.clone(),
        EVT_WIN_CAPTURE_SESSIONS,
        vec![Argument::Uint(2)],
    );
    let output = sv.output_id("A");
    s.send(
        &mut sv,
        win.clone(),
        EVT_WIN_FULLSCREEN_REQUESTED,
        vec![Argument::Object(output)],
    );
    assert_eq!(s.state.wm.scratchpad[0].title.as_deref(), Some("new"));
    assert_eq!(s.state.wm.scratchpad[0].geom.capture_sessions, 2);
    assert!(!s.state.wm.scratchpad[0].geom.is_fullscreen);

    s.send(&mut sv, win, EVT_WIN_CLOSED, vec![]);
    assert!(
        s.state.wm.scratchpad.is_empty(),
        "closed hidden window removed"
    );
}

#[test]
fn stash_clears_fullscreen_and_maximize_and_forces_floating() {
    let (mut s, mut sv) = setup();
    let win = add_titled(&mut s, &mut sv, "full");
    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::ToggleFullscreen,
    );
    s.manage(&mut sv);
    assert!(
        s.state.wm.outputs[0].workspace_list[0].window_list[0]
            .geom
            .is_fullscreen
    );

    sv.clear_request_log();
    stash(&mut s, &mut sv);
    let hidden = &s.state.wm.scratchpad[0];
    assert!(!hidden.geom.is_fullscreen);
    assert!(!hidden.geom.is_maximized_to_edges);
    assert!(hidden.geom.is_floating);
    assert_eq!(
        count_requests(&sv, &win, REQ_WIN_EXIT_FULLSCREEN),
        1,
        "stashing must release the compositor fullscreen handoff"
    );
}

#[test]
fn toggle_from_another_workspace_summons_the_shown_window() {
    let (mut s, mut sv) = setup();
    let declare = |s: &mut Session, sv: &mut MiniServer| {
        s.config_mut().workspace = ["work", "two"]
            .iter()
            .map(|name| crate::types::WorkspaceName {
                name: (*name).into(),
                output: None,
            })
            .collect();
        crate::layout::update(&mut s.state.wm);
        s.manage(sv);
    };
    let focus = |s: &mut Session, sv: &mut MiniServer, name: &str| {
        crate::keybinding::dispatch_action(
            &mut s.state,
            &KeybindingAction::FocusWorkspaceName(name.into()),
        );
        s.manage(sv);
    };
    declare(&mut s, &mut sv);
    focus(&mut s, &mut sv, "work");
    add_titled(&mut s, &mut sv, "floating");
    stash(&mut s, &mut sv);
    toggle(&mut s, &mut sv);
    assert_eq!(workspace_windows(&s), 1);

    focus(&mut s, &mut sv, "two");
    assert!(
        s.state.wm.outputs[0].workspace_list[0]
            .window_list
            .is_empty()
            || s.state.wm.outputs[0].workspace_list[1]
                .window_list
                .is_empty(),
        "the named destination is empty before the toggle"
    );

    toggle(&mut s, &mut sv);
    let (output_idx, workspace_idx) = s.state.wm.workspace_named("two").unwrap();
    assert_eq!(output_idx, 0);
    assert!(
        s.state.wm.outputs[0]
            .workspace_list
            .iter()
            .find(|ws| ws.name.as_deref() == Some("work"))
            .is_some_and(|ws| ws.window_list.is_empty()),
        "the shown window left work"
    );
    assert_eq!(
        s.state.wm.outputs[output_idx].workspace_list[workspace_idx]
            .window_list
            .len(),
        1,
        "summoned to two"
    );
    assert_eq!(
        s.state.wm.outputs[output_idx].focused_workspace_idx(),
        workspace_idx
    );
    assert_eq!(focused_title(&s), Some("floating"));
}

#[test]
fn a_shown_sticky_scratchpad_does_not_follow_the_focused_workspace() {
    let (mut s, mut sv) = setup();
    s.config_mut().workspace = ["work", "two"]
        .iter()
        .map(|name| crate::types::WorkspaceName {
            name: (*name).into(),
            output: None,
        })
        .collect();
    crate::layout::update(&mut s.state.wm);
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("work".into()),
    );
    s.manage(&mut sv);
    add_titled(&mut s, &mut sv, "sticky");
    stash(&mut s, &mut sv);
    toggle(&mut s, &mut sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ToggleStickyWindow);
    s.manage(&mut sv);

    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("two".into()),
    );
    s.manage(&mut sv);

    let (output_idx, work) = s.state.wm.workspace_named("work").unwrap();
    let (_, two) = s.state.wm.workspace_named("two").unwrap();
    assert_eq!(
        s.state.wm.outputs[output_idx].workspace_list[work]
            .window_list
            .len(),
        1,
        "shown scratchpad stayed on its workspace"
    );
    assert!(
        s.state.wm.outputs[output_idx].workspace_list[two]
            .window_list
            .is_empty(),
        "sticky migration must not move a scratchpad window"
    );
}

#[test]
fn stashing_a_tiled_window_centers_its_floating_rect() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "tiled");
    let before = s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .current;
    stash(&mut s, &mut sv);
    let floating = s.state.wm.scratchpad[0].geom.floating;
    assert_ne!(floating, before, "a tiled window gets a floating rest rect");
    assert!(floating.width > 0 && floating.height > 0);
}

#[test]
fn stashing_a_floating_window_keeps_its_rect() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "floating");
    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::ToggleWorkspaceFloating,
    );
    s.manage(&mut sv);
    s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .floating
        .x = 123;
    let before = s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .floating;
    stash(&mut s, &mut sv);
    assert_eq!(s.state.wm.scratchpad[0].geom.floating, before);
}

#[test]
fn scratchpad_rule_ignores_open_on_workspace_and_output() {
    let (mut s, mut sv) = setup();
    s.config_mut().window_rules.push(WindowRule {
        app_id: Some("scratch".into()),
        scratchpad: true,
        open_on_workspace: Some(crate::types::WorkspaceTarget::Number(9)),
        ..WindowRule::default()
    });
    let win = s.add_pending_window(&mut sv);
    s.send(
        &mut sv,
        win.clone(),
        EVT_WIN_APP_ID,
        vec![Argument::Str(Some(Box::new(
            CString::new("scratch").unwrap(),
        )))],
    );
    s.map_window(&mut sv, &win);
    s.manage(&mut sv);

    assert_eq!(s.state.wm.scratchpad.len(), 1);
    assert!(
        s.state
            .wm
            .outputs
            .iter()
            .flat_map(|output| &output.workspace_list)
            .all(|workspace| workspace.window_list.is_empty()),
        "open_on_workspace must not establish a home"
    );
    toggle(&mut s, &mut sv);
    assert_eq!(s.state.wm.outputs[0].focused_workspace_idx(), 0);
    assert_eq!(workspace_windows(&s), 1);
}

#[test]
fn scratchpad_actions_parse_and_have_no_defaults() {
    let config: crate::types::Config = toml::from_str(
        "[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = \"toggle_scratchpad\"\n",
    )
    .unwrap();
    assert_eq!(
        config.keybindings[0].action,
        KeybindingAction::ToggleScratchpad
    );
    assert!(
        crate::keybinding::default_keybindings()
            .iter()
            .all(|binding| !matches!(
                binding.action,
                KeybindingAction::StashWindow | KeybindingAction::ToggleScratchpad
            )),
        "new actions must not change the default keybinding table"
    );

    let rule: crate::types::WindowRule =
        toml::from_str("app_id = \"x\"\nscratchpad = true\n").unwrap();
    assert!(rule.scratchpad);
    assert!(!crate::types::WindowRule::default().scratchpad);
}

#[test]
fn output_removal_before_migration_retracts_the_shown_window() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "on-a");
    stash(&mut s, &mut sv);
    toggle(&mut s, &mut sv); // shown on A

    s.add_output(&mut sv, "B", (1920, 0), (1920, 1080));
    s.manage(&mut sv);
    s.state.wm.focused_output_idx = Some(0);
    s.manage(&mut sv);

    let a = sv.output_id("A");
    s.send(&mut sv, a, EVT_OUT_REMOVED, vec![]);
    s.manage(&mut sv);
    s.check_consistent();

    assert_eq!(s.state.wm.outputs.len(), 1);
    assert_eq!(
        s.state.wm.scratchpad.len(),
        1,
        "A's shown scratchpad was retracted, not migrated or closed"
    );
    assert!(
        s.state.wm.outputs[0].workspace_list[0]
            .window_list
            .is_empty(),
        "the retracted window did not migrate into B"
    );
}

#[test]
fn showing_after_an_output_change_clamps_or_centers_on_the_new_output() {
    let (mut s, mut sv) = setup();
    add_titled(&mut s, &mut sv, "moved");
    stash(&mut s, &mut sv);

    s.add_output(&mut sv, "B", (1920, 0), (1920, 1080));
    s.manage(&mut sv);
    s.state.wm.focused_output_idx = Some(1);
    toggle(&mut s, &mut sv);

    let ws = &s.state.wm.outputs[1].workspace_list[0];
    assert_eq!(ws.window_list.len(), 1, "shown on the focused output B");
    let floating = ws.window_list[0].geom.floating;
    assert!(
        floating.x >= 1920,
        "the old A rectangle must not stay off the B output: {floating:?}"
    );
}

#[test]
fn closing_the_prior_focus_clears_it_and_retract_does_not_jump() {
    let (mut s, mut sv) = setup();
    let prior = add_titled(&mut s, &mut sv, "prior");
    add_titled(&mut s, &mut sv, "scratch");
    stash(&mut s, &mut sv);
    toggle(&mut s, &mut sv);
    assert!(s.state.wm.scratchpad_prior_focus.is_some());

    s.send(&mut sv, prior, EVT_WIN_CLOSED, vec![]);
    assert!(
        s.state.wm.scratchpad_prior_focus.is_none(),
        "a closed prior focus must be forgotten"
    );
    toggle(&mut s, &mut sv);
    assert_eq!(s.state.wm.scratchpad.len(), 1);
}

#[test]
fn ctl_focus_during_overview_shows_and_focuses_the_hidden_window() {
    let (mut s, mut sv) = setup();
    let _visible = add_tagged(&mut s, &mut sv, "id-visible", "visible");
    add_tagged(&mut s, &mut sv, "id-hidden", "hidden");
    stash(&mut s, &mut sv);

    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::EnterOverview,
    );
    s.manage(&mut sv);
    assert!(s.state.wm.overview_state.is_some(), "overview entered");

    assert_eq!(
        crate::ctl::handle_line(&mut s.state, "focus id-hidden"),
        "ok\n"
    );
    s.manage(&mut sv);

    assert!(
        s.state.wm.overview_state.is_none(),
        "focusing a hidden window must not leave a stale overview"
    );
    assert_eq!(focused_title(&s), Some("hidden"));
    s.check_consistent();
}

#[test]
fn showing_a_scratchpad_does_not_change_on_overflow_centering() {
    let (mut s, mut sv) = setup();
    s.config_mut().center_focused_window = crate::types::CenterFocused::OnOverflow;
    let _tiled = add_titled(&mut s, &mut sv, "wide");
    s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .proportion = 0.6;
    s.state.wm.status = crate::types::Status::Layout;
    s.manage(&mut sv);
    add_titled(&mut s, &mut sv, "scratch");
    stash(&mut s, &mut sv);
    let before = s.state.wm.outputs[0].workspace_list[0].window_list[0]
        .geom
        .finish;
    assert!(!s.state.wm.outputs[0].workspace_list[0].on_overflow_center);

    toggle(&mut s, &mut sv);

    assert!(
        !s.state.wm.outputs[0].workspace_list[0].on_overflow_center,
        "showing a floating window must not latch on-overflow centering"
    );
    assert_eq!(
        s.state.wm.outputs[0].workspace_list[0].window_list[0]
            .geom
            .finish,
        before,
        "the tiled strip must not move when a scratchpad window is shown"
    );
}

#[test]
fn rule_stash_ignores_open_on_output_for_its_floating_rectangle() {
    let (mut s, mut sv) = setup();
    s.add_output(&mut sv, "B", (1920, 0), (1920, 1080));
    s.manage(&mut sv);
    s.state.wm.focused_output_idx = Some(0);
    s.state.wm.outputs[0].set_focused_workspace_idx(0);
    s.state.wm.status = crate::types::Status::Layout;
    s.manage(&mut sv);
    s.config_mut().window_rules.push(WindowRule {
        app_id: Some("scratch".into()),
        open_on_output: Some("B".into()),
        scratchpad: true,
        ..WindowRule::default()
    });
    let win = s.add_pending_window(&mut sv);
    for (opcode, value) in [(EVT_WIN_APP_ID, "scratch"), (EVT_WIN_TITLE, "scratch")] {
        s.send(
            &mut sv,
            win.clone(),
            opcode,
            vec![Argument::Str(Some(Box::new(CString::new(value).unwrap())))],
        );
    }
    s.map_window(&mut sv, &win);
    s.manage(&mut sv);

    assert_eq!(s.state.wm.scratchpad.len(), 1);
    let hidden = &s.state.wm.scratchpad[0];
    assert!(
        hidden.geom.floating.x < 1920,
        "the ignored open_on_output must not seed the hidden rectangle: {:?}",
        hidden.geom.floating
    );

    toggle(&mut s, &mut sv);
    assert_eq!(workspace_windows(&s), 1, "Show uses the focused output");
    assert_eq!(focused_title(&s), Some("scratch"));
}

#[test]
fn stash_and_show_update_mru_without_a_manage_pass() {
    let (mut s, mut sv) = setup();
    add_tagged(&mut s, &mut sv, "id-a", "a");
    assert_eq!(s.state.wm.mru, vec!["id-a"]);

    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::StashWindow,
    );
    assert!(
        !s.state.wm.mru.iter().any(|id| id == "id-a"),
        "Stash must remove the identifier synchronously, before any focus pass"
    );

    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::ToggleScratchpad,
    );
    assert_eq!(
        s.state.wm.mru.first().map(String::as_str),
        Some("id-a"),
        "Show must promote the identifier synchronously"
    );

    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::ToggleScratchpad,
    );
    assert!(
        !s.state.wm.mru.iter().any(|id| id == "id-a"),
        "Retract must remove the identifier synchronously"
    );
}

#[test]
fn showing_a_scratchpad_keeps_an_existing_on_overflow_centering() {
    let (mut s, mut sv) = setup();
    s.config_mut().center_focused_window = crate::types::CenterFocused::OnOverflow;
    add_titled(&mut s, &mut sv, "scratch");
    stash(&mut s, &mut sv);
    s.state.wm.scratchpad[0].geom.proportion = 0.1;

    add_titled(&mut s, &mut sv, "left");
    add_titled(&mut s, &mut sv, "right");
    for window in &mut s.state.wm.outputs[0].workspace_list[0].window_list {
        window.geom.proportion = 0.6;
    }
    s.state.wm.status = crate::types::Status::Layout;
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &crate::actions::KeybindingAction::FocusWindowLeft,
    );
    s.manage(&mut sv);

    let workspace = &s.state.wm.outputs[0].workspace_list[0];
    assert!(workspace.on_overflow_center, "wide pair latched centering");
    let before = workspace.window_list[0].geom.finish;

    toggle(&mut s, &mut sv);

    let workspace = &s.state.wm.outputs[0].workspace_list[0];
    assert!(
        workspace.on_overflow_center,
        "Show must keep the existing on-overflow decision"
    );
    assert_eq!(
        workspace.window_list[0].geom.finish, before,
        "the tiled strip must stay centered when Show does not change its decision"
    );
}
