// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: 0BSD

//! Dynamic workspace model scenarios: eager named workspaces, the trailing
//! empty workspace, pruning and positional resolution.

use super::*;
use crate::actions::KeybindingAction;
use crate::types::{WorkspaceId, WorkspaceName};

fn names(names: &[&str]) -> Vec<WorkspaceName> {
    names
        .iter()
        .map(|name| WorkspaceName {
            name: (*name).into(),
            output: None,
        })
        .collect()
}

fn declare(s: &mut Session, sv: &mut MiniServer, workspaces: Vec<WorkspaceName>) {
    s.config_mut().workspace = workspaces;
    crate::layout::update(&mut s.state.wm);
    s.manage(sv);
}

fn output_with_seat(s: &mut Session, sv: &mut MiniServer, name: &str) {
    s.add_seat(sv);
    s.manage(sv);
    s.add_output(sv, name, (0, 0), (1920, 1080));
    s.manage(sv);
}

fn workspace<'a>(s: &'a Session, name: &str) -> &'a crate::types::Workspace {
    let (output_idx, workspace_idx) = s.state.wm.workspace_named(name).unwrap();
    &s.state.wm.outputs[output_idx].workspace_list[workspace_idx]
}

fn focused_workspace(s: &Session) -> &crate::types::Workspace {
    let wm = &s.state.wm;
    let output = &wm.outputs[wm.focused_output_idx.unwrap()];
    &output.workspace_list[output.focused_workspace_idx()]
}

#[test]
fn declared_names_exist_eagerly_in_order_before_the_tail() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    declare(&mut s, &mut sv, names(&["chat", "mail"]));

    let workspaces = &s.state.wm.outputs[0].workspace_list;
    assert_eq!(
        workspaces
            .iter()
            .map(|workspace| workspace.name.as_deref())
            .collect::<Vec<_>>(),
        vec![Some("chat"), Some("mail"), None],
        "declaration order, then the trailing empty workspace"
    );
    assert!(workspaces[2].window_list.is_empty());
    assert_eq!(
        s.state.wm.outputs[0].focused_workspace, workspaces[2].id,
        "focus stays on the tail; names do not steal it"
    );
}

#[test]
fn a_name_without_its_preferred_output_uses_the_primary_and_keeps_home() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "eDP-1");
    s.add_output(&mut sv, "HDMI-A-1", (1920, 0), (1920, 1080));
    s.manage(&mut sv);

    declare(
        &mut s,
        &mut sv,
        vec![WorkspaceName {
            name: "chat".into(),
            output: Some("DP-9".into()),
        }],
    );

    let (output_idx, _) = s.state.wm.workspace_named("chat").unwrap();
    assert_eq!(output_idx, 0, "the absent preferred output falls back");
    assert_eq!(
        workspace(&s, "chat").home_output.as_deref(),
        Some("DP-9"),
        "home still points at the preferred output"
    );
}

#[test]
fn a_pooled_name_lands_on_the_first_output() {
    let (mut s, mut sv) = build();
    s.add_seat(&mut sv);
    // No output yet: the declaration lives in the no-output pool.
    s.config_mut().workspace = names(&["chat"]);
    crate::layout::update(&mut s.state.wm);
    assert!(s.state.wm.outputs.is_empty());
    assert_eq!(s.state.wm.workspace_pool.len(), 1);

    s.add_output(&mut sv, "A", (0, 0), (1920, 1080));
    s.manage(&mut sv);

    assert!(s.state.wm.workspace_pool.is_empty());
    assert_eq!(workspace(&s, "chat").home_output.as_deref(), Some("A"));
}

#[test]
fn a_window_on_the_tail_consumes_it_and_grows_a_new_tail() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    assert_eq!(s.state.wm.outputs[0].workspace_list.len(), 1);

    s.add_window(&mut sv);
    s.manage(&mut sv);
    let workspaces = &s.state.wm.outputs[0].workspace_list;
    assert_eq!(workspaces.len(), 2, "used tail plus a fresh one");
    assert_eq!(workspaces[0].window_list.len(), 1);
    assert!(workspaces[1].window_list.is_empty());
    assert_eq!(s.state.wm.outputs[0].focused_workspace, workspaces[0].id);

    // Focusing the tail alone parks the view there; it must not append
    // another empty workspace.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(2));
    s.manage(&mut sv);
    assert_eq!(s.state.wm.outputs[0].workspace_list.len(), 2);
    assert_eq!(
        s.state.wm.outputs[0].focused_workspace_idx(),
        1,
        "the tail can be focused without growing"
    );
}

#[test]
fn numeric_positions_clamp_to_the_tail_and_do_not_create_empties() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    s.add_window(&mut sv);
    s.manage(&mut sv);
    assert_eq!(s.state.wm.outputs[0].workspace_list.len(), 2);

    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(99));
    s.manage(&mut sv);
    assert_eq!(
        s.state.wm.outputs[0].workspace_list.len(),
        2,
        "a number past the end does not create intermediates"
    );
    assert_eq!(s.state.wm.outputs[0].focused_workspace_idx(), 1);

    // Moving to the clamped tail consumes it and appends one new tail. The
    // emptied source workspace is unnamed and unfocused, so pruning removes it
    // instead of leaving a chain of empties.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(1));
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::MoveWindowToWorkspaceNumber(99),
    );
    s.manage(&mut sv);
    let workspaces = &s.state.wm.outputs[0].workspace_list;
    assert_eq!(workspaces.len(), 2);
    assert_eq!(workspaces[0].window_list.len(), 1);
    assert_eq!(workspaces[1].window_list.len(), 0);
    assert_eq!(
        s.state.wm.outputs[0].focused_workspace_idx(),
        0,
        "focus follows the window onto the consumed tail"
    );
}

#[test]
fn a_numeric_window_rule_clamps_to_the_tail() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    s.config_mut().window_rules = vec![crate::types::WindowRule {
        app_id: Some("foot".into()),
        open_on_workspace: Some(crate::types::WorkspaceTarget::Number(42)),
        ..crate::types::WindowRule::default()
    }];
    let win = s.add_pending_window(&mut sv);
    s.send(
        &mut sv,
        win.clone(),
        EVT_WIN_APP_ID,
        vec![Argument::Str(Some(Box::new(CString::new("foot").unwrap())))],
    );
    s.map_window(&mut sv, &win);
    s.manage(&mut sv);

    let workspaces = &s.state.wm.outputs[0].workspace_list;
    assert_eq!(workspaces.len(), 2);
    assert_eq!(workspaces[0].window_list.len(), 1, "opened on the tail");
}

#[test]
fn empty_unfocused_unnamed_workspaces_prune_but_focused_ones_wait() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    declare(&mut s, &mut sv, names(&["other"]));
    s.add_window(&mut sv);
    s.manage(&mut sv);

    // Stashing empties the focused workspace. With only the tail beside it,
    // the last-two-empty rule keeps the focused one: it is still present, now
    // as the trailing workspace.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::StashWindow);
    s.manage(&mut sv);
    let parked = focused_workspace(&s).id;
    assert!(focused_workspace(&s).window_list.is_empty());
    assert!(
        s.state.wm.outputs[0]
            .workspace_list
            .iter()
            .any(|workspace| workspace.id == parked),
        "a focused empty workspace stays"
    );

    // Use it again, then move the window to a named workspace. The source is
    // now empty, unnamed and unfocused with the tail after it, so it prunes.
    s.add_window(&mut sv);
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::MoveWindowToWorkspaceName("other".into()),
    );
    s.manage(&mut sv);
    assert!(
        s.state.wm.outputs[0]
            .workspace_list
            .iter()
            .all(|workspace| workspace.id != parked),
        "an empty unfocused unnamed workspace is pruned"
    );
    assert_eq!(workspace(&s, "other").window_list.len(), 1);
}

#[test]
fn named_empty_workspaces_persist() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    declare(&mut s, &mut sv, names(&["chat"]));
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("chat".into()),
    );
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::StashWindow);
    s.manage(&mut sv);
    assert!(workspace(&s, "chat").window_list.is_empty());

    // Leave the empty named workspace; it must not be pruned.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::FocusWorkspaceNumber(2));
    s.manage(&mut sv);
    assert!(workspace(&s, "chat").window_list.is_empty());
    assert!(
        s.state.wm.workspace_named("chat").is_some(),
        "named empty workspaces survive focus leaving"
    );
}

#[test]
fn last_two_empty_workspaces_keep_the_focused_one() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    s.add_window(&mut sv);
    s.manage(&mut sv);
    // Stash leaves a focused empty and the tail: two empty unnamed
    // workspaces at the end. The focused one wins, so only it remains.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::StashWindow);
    s.manage(&mut sv);
    let focused = s.state.wm.outputs[0].focused_workspace;
    s.state.wm.settle_workspaces();
    let workspaces = &s.state.wm.outputs[0].workspace_list;
    assert_eq!(workspaces.len(), 1, "one of the two empties is removed");
    assert_eq!(workspaces[0].id, focused, "the focused one is kept");
}

#[test]
fn reload_preserves_names_identity_position_and_home() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    let path =
        std::env::temp_dir().join(format!("tailrace-workspaces-reload-{}", std::process::id()));
    s.state.config_path = Some(path.clone());
    std::fs::write(
        &path,
        "[[workspace]]\nname = \"chat\"\noutput = \"A\"\n[[workspace]]\nname = \"mail\"\n",
    )
    .unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);

    let (chat_output, chat_idx) = s.state.wm.workspace_named("chat").unwrap();
    let chat = s.state.wm.outputs[chat_output].workspace_list[chat_idx].id;
    let home = workspace(&s, "chat").home_output.clone();
    let order: Vec<Option<String>> = s.state.wm.outputs[0]
        .workspace_list
        .iter()
        .map(|workspace| workspace.name.clone())
        .collect();

    // Re-declare both names and change only chat's preference.
    std::fs::write(
        &path,
        "[[workspace]]\nname = \"chat\"\noutput = \"B\"\n[[workspace]]\nname = \"mail\"\n",
    )
    .unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);

    assert_eq!(
        s.state.wm.workspace_named("chat").map(|(_, idx)| idx),
        Some(chat_idx),
        "reload does not move an existing name"
    );
    assert_eq!(workspace(&s, "chat").id, chat, "identity is preserved");
    assert_eq!(
        workspace(&s, "chat").home_output,
        home,
        "a changed preference applies to later creations"
    );
    assert_eq!(
        s.state.wm.outputs[0]
            .workspace_list
            .iter()
            .map(|workspace| workspace.name.clone())
            .collect::<Vec<_>>(),
        order,
        "declaration order and position are unchanged"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn reload_unnames_removed_declarations_and_redeclare_creates_a_new_workspace() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    let path =
        std::env::temp_dir().join(format!("tailrace-workspaces-unname-{}", std::process::id()));
    s.state.config_path = Some(path.clone());
    std::fs::write(&path, "[[workspace]]\nname = \"chat\"\n").unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);
    let first = workspace(&s, "chat").id;

    // Leave a window on the workspace, then remove the declaration: the
    // workspace survives as an unnamed dynamic workspace.
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::FocusWorkspaceName("chat".into()),
    );
    s.manage(&mut sv);
    s.add_window(&mut sv);
    s.manage(&mut sv);

    std::fs::write(&path, "").unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);
    assert!(s.state.wm.workspace_named("chat").is_none());
    let survivor = s
        .state
        .wm
        .outputs
        .iter()
        .flat_map(|output| &output.workspace_list)
        .find(|workspace| workspace.id == first)
        .expect("a workspace with windows survives un-naming");
    assert!(survivor.name.is_none());
    assert_eq!(survivor.window_list.len(), 1);

    // An empty removed declaration is pruned, and re-declaring the name later
    // creates a new named workspace, not a rename of the old one.
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::StashWindow);
    s.manage(&mut sv);
    std::fs::write(&path, "").unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);
    std::fs::write(&path, "[[workspace]]\nname = \"chat\"\n").unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);
    let second = workspace(&s, "chat").id;
    assert_ne!(second, first, "re-declaring creates a new workspace");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_reload_that_still_references_a_removed_name_is_rejected() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    let path =
        std::env::temp_dir().join(format!("tailrace-workspaces-stale-{}", std::process::id()));
    s.state.config_path = Some(path.clone());
    std::fs::write(&path, "[[workspace]]\nname = \"chat\"\n").unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);

    // The declaration is gone but the binding still names it: the reload must
    // fail and keep the running configuration.
    std::fs::write(
        &path,
        "[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = { focus_workspace_name = \"chat\" }\n",
    )
    .unwrap();
    crate::keybinding::dispatch_action(&mut s.state, &KeybindingAction::ReloadConfig);
    s.manage(&mut sv);

    assert!(
        s.state.wm.workspace_named("chat").is_some(),
        "the running config (and its workspace) is kept"
    );
    assert_eq!(s.state.wm.config.workspace.len(), 1);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn workspace_identity_is_never_reused_after_pruning() {
    let (mut s, mut sv) = build();
    output_with_seat(&mut s, &mut sv, "A");
    declare(&mut s, &mut sv, names(&["other"]));
    s.add_window(&mut sv);
    s.manage(&mut sv);
    let used: WorkspaceId = focused_workspace(&s).id;
    crate::keybinding::dispatch_action(
        &mut s.state,
        &KeybindingAction::MoveWindowToWorkspaceName("other".into()),
    );
    s.manage(&mut sv);
    // The used workspace is pruned; nothing may reuse its identity, and the
    // output still ends with a fresh tail.
    assert!(!s.state.wm.outputs[0].workspace_list.is_empty());
    assert!(
        s.state.wm.outputs[0]
            .workspace_list
            .iter()
            .all(|workspace| workspace.id != used)
    );
}
