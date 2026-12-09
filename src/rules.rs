// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Window-rule evaluation: turn a matching set of configuration rules into the
//! initial placement of a newly mapped window. Rules are applied once, when
//! the window is mapped; the caller owns the live output state.

use crate::types::{Config, ContentBounds, WorkspaceTarget};

/// The set of window fields that influence rule matching.
#[derive(Debug, Clone, Copy)]
pub struct RuleQuery<'a> {
    pub app_id: Option<&'a str>,
    pub title: Option<&'a str>,
    pub has_parent: bool,
    /// The client's own size limits, before any rule overrides.
    pub client_bounds: ContentBounds,
}

/// Where a newly placed window lives. A scratchpad window has no workspace
/// home until it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowHome {
    Scratchpad,
    Workspace {
        output_idx: usize,
        workspace_idx: usize,
    },
}

/// All rule-derived state needed to construct a new window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowPlacement {
    pub home: WindowHome,
    pub is_floating: bool,
    pub is_fullscreen: bool,
    pub proportion: f32,
    pub bounds: ContentBounds,
}

/// Resolve all matching rules once, preserving the configuration's per-field
/// precedence: `floating`, `scratchpad`, `open_fullscreen` and
/// `open_maximized` are any-match, every other effect is first-match.
pub fn resolve(
    config: &Config,
    query: RuleQuery<'_>,
    focused_output_idx: usize,
    output_index: impl Fn(&str) -> Option<usize>,
    focused_workspace_idx: impl Fn(usize) -> usize,
) -> WindowPlacement {
    let mut is_scratchpad = false;
    let mut is_floating = false;
    let mut is_fullscreen = false;
    let mut is_maximized = false;
    let mut open_on_workspace = None;
    let mut open_on_output = None;
    let mut default_window_width = None;
    let mut min_width = None;
    let mut max_width = None;

    for rule in config
        .window_rules
        .iter()
        .filter(|rule| rule.matches(query.app_id, query.title))
    {
        is_scratchpad |= rule.scratchpad;
        is_floating |= rule.floating;
        is_fullscreen |= rule.open_fullscreen;
        is_maximized |= rule.open_maximized;
        if open_on_workspace.is_none() {
            open_on_workspace = rule.open_on_workspace.as_ref();
        }
        if open_on_output.is_none() {
            open_on_output = rule.open_on_output.as_deref();
        }
        if default_window_width.is_none() {
            default_window_width = rule.default_window_width;
        }
        if min_width.is_none() {
            min_width = rule.min_width;
        }
        if max_width.is_none() {
            max_width = rule.max_width;
        }
    }

    let configured_proportion = default_window_width.unwrap_or(config.default_window_width);
    let mut bounds = query.client_bounds;
    if let Some(min_width) = min_width {
        bounds.min_width = min_width;
    }
    if let Some(max_width) = max_width {
        bounds.max_width = max_width;
    }
    let is_floating = is_floating || query.has_parent || is_scratchpad;

    // A scratchpad window is hidden, so fullscreen and maximized describe
    // nothing. A floating window can be fullscreen, but maximizing is defined
    // as the tiled column width and does not apply to it.
    if is_scratchpad {
        return WindowPlacement {
            home: WindowHome::Scratchpad,
            is_floating,
            is_fullscreen: false,
            proportion: configured_proportion,
            bounds,
        };
    }
    let proportion = if is_maximized && !is_floating {
        1.0
    } else {
        configured_proportion
    };

    let (name_output, target_slot) = match open_on_workspace {
        Some(WorkspaceTarget::Number(number)) => (None, number.checked_sub(1)),
        Some(WorkspaceTarget::Name(name)) => config
            .workspace_slot(name)
            .map_or((None, None), |(output, slot)| (output, Some(slot))),
        None => (None, None),
    };
    let output_name = open_on_output.or(name_output);
    let output_idx = output_name
        .and_then(output_index)
        .unwrap_or(focused_output_idx);
    let workspace_idx = target_slot.unwrap_or_else(|| focused_workspace_idx(output_idx));

    WindowPlacement {
        home: WindowHome::Workspace {
            output_idx,
            workspace_idx,
        },
        is_floating,
        is_fullscreen,
        proportion,
        bounds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{WindowRule, WorkspaceName, WorkspaceTarget};

    const OUTPUTS: [&str; 2] = ["A", "B"];

    #[derive(Debug)]
    struct Case {
        name: &'static str,
        rules: Vec<WindowRule>,
        workspaces: Vec<WorkspaceName>,
        focused_output: usize,
        focused_workspaces: [usize; 2],
        query: RuleQuery<'static>,
        expected: WindowPlacement,
    }

    fn rule(app_id: &'static str) -> WindowRule {
        WindowRule {
            app_id: Some(app_id.into()),
            ..WindowRule::default()
        }
    }

    fn workspace(name: &'static str, slot: usize, output: Option<&'static str>) -> WorkspaceName {
        WorkspaceName {
            name: name.into(),
            slot,
            output: output.map(Into::into),
        }
    }

    #[test]
    fn rule_matrix_preserves_field_precedence_and_home() {
        let mut first = rule("foot");
        first.open_on_output = Some("B".into());
        first.default_window_width = Some(0.25);
        first.min_width = Some(100);

        let mut second = rule("foot");
        second.open_on_output = Some("A".into());
        second.default_window_width = Some(0.75);
        second.max_width = Some(300);
        second.floating = true;

        let mut named = rule("foot");
        named.open_on_workspace = Some(WorkspaceTarget::Name("chat".into()));

        let mut explicit = rule("foot");
        explicit.open_on_output = Some("A".into());

        let mut missing_output = rule("foot");
        missing_output.open_on_workspace = Some(WorkspaceTarget::Name("chat".into()));

        let mut zero_workspace = rule("foot");
        zero_workspace.open_on_workspace = Some(WorkspaceTarget::Number(0));

        let mut scratch = rule("scratch");
        scratch.scratchpad = true;
        scratch.open_on_workspace = Some(WorkspaceTarget::Number(9));
        scratch.open_on_output = Some("B".into());
        scratch.default_window_width = Some(0.25);
        scratch.min_width = Some(100);
        scratch.max_width = Some(300);

        // `open_maximized` is any-match for tiled windows only; a rule that
        // also sets a width does not stop another rule from maximizing it.
        let mut maximized = rule("video");
        maximized.open_maximized = true;
        maximized.default_window_width = Some(0.25);

        let mut fullscreen = rule("video");
        fullscreen.open_fullscreen = true;

        let mut floating_fullscreen = rule("picture");
        floating_fullscreen.floating = true;
        floating_fullscreen.open_maximized = true;
        floating_fullscreen.open_fullscreen = true;
        floating_fullscreen.default_window_width = Some(0.25);

        let mut scratch_fullscreen = rule("scratch");
        scratch_fullscreen.scratchpad = true;
        scratch_fullscreen.open_fullscreen = true;
        scratch_fullscreen.open_maximized = true;
        scratch_fullscreen.default_window_width = Some(0.25);

        let cases = vec![
            Case {
                name: "first-match effects, any-match booleans",
                rules: vec![first, second],
                workspaces: vec![],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("foot"),
                    title: None,
                    has_parent: false,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Workspace {
                        output_idx: 1,
                        workspace_idx: 2,
                    },
                    is_floating: true,
                    is_fullscreen: false,
                    proportion: 0.25,
                    bounds: ContentBounds {
                        min_width: 100,
                        max_width: 300,
                        ..ContentBounds::default()
                    },
                },
            },
            Case {
                name: "explicit output overrides named workspace output, slot remains",
                rules: vec![named, explicit],
                workspaces: vec![workspace("chat", 4, Some("B"))],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("foot"),
                    title: None,
                    has_parent: false,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Workspace {
                        output_idx: 0,
                        workspace_idx: 3,
                    },
                    is_floating: false,
                    is_fullscreen: false,
                    proportion: Config::default().default_window_width,
                    bounds: ContentBounds::default(),
                },
            },
            Case {
                name: "missing output falls back to focused output, named slot remains",
                rules: vec![missing_output],
                workspaces: vec![workspace("chat", 4, Some("HDMI-A-1"))],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("foot"),
                    title: None,
                    has_parent: false,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Workspace {
                        output_idx: 0,
                        workspace_idx: 3,
                    },
                    is_floating: false,
                    is_fullscreen: false,
                    proportion: Config::default().default_window_width,
                    bounds: ContentBounds::default(),
                },
            },
            Case {
                name: "zero workspace number stays total and falls back",
                rules: vec![zero_workspace],
                workspaces: vec![],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("foot"),
                    title: None,
                    has_parent: false,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Workspace {
                        output_idx: 0,
                        workspace_idx: 1,
                    },
                    is_floating: false,
                    is_fullscreen: false,
                    proportion: Config::default().default_window_width,
                    bounds: ContentBounds::default(),
                },
            },
            Case {
                name: "scratchpad ignores home but keeps size",
                rules: vec![scratch],
                workspaces: vec![],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("scratch"),
                    title: None,
                    has_parent: false,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Scratchpad,
                    is_floating: true,
                    is_fullscreen: false,
                    proportion: 0.25,
                    bounds: ContentBounds {
                        min_width: 100,
                        max_width: 300,
                        ..ContentBounds::default()
                    },
                },
            },
            Case {
                name: "a dialog floats without rules",
                rules: vec![],
                workspaces: vec![],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("anything"),
                    title: None,
                    has_parent: true,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Workspace {
                        output_idx: 0,
                        workspace_idx: 1,
                    },
                    is_floating: true,
                    is_fullscreen: false,
                    proportion: Config::default().default_window_width,
                    bounds: ContentBounds::default(),
                },
            },
            Case {
                name: "open_maximized and open_fullscreen are any-match",
                rules: vec![maximized, fullscreen],
                workspaces: vec![],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("video"),
                    title: None,
                    has_parent: false,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Workspace {
                        output_idx: 0,
                        workspace_idx: 1,
                    },
                    is_floating: false,
                    is_fullscreen: true,
                    proportion: 1.0,
                    bounds: ContentBounds::default(),
                },
            },
            Case {
                name: "open_maximized is ignored for floating windows, fullscreen is honored",
                rules: vec![floating_fullscreen],
                workspaces: vec![],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("picture"),
                    title: None,
                    has_parent: false,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Workspace {
                        output_idx: 0,
                        workspace_idx: 1,
                    },
                    is_floating: true,
                    is_fullscreen: true,
                    proportion: 0.25,
                    bounds: ContentBounds::default(),
                },
            },
            Case {
                name: "scratchpad ignores fullscreen and maximized",
                rules: vec![scratch_fullscreen],
                workspaces: vec![],
                focused_output: 0,
                focused_workspaces: [1, 2],
                query: RuleQuery {
                    app_id: Some("scratch"),
                    title: None,
                    has_parent: false,
                    client_bounds: ContentBounds::default(),
                },
                expected: WindowPlacement {
                    home: WindowHome::Scratchpad,
                    is_floating: true,
                    is_fullscreen: false,
                    proportion: 0.25,
                    bounds: ContentBounds::default(),
                },
            },
        ];

        for case in cases {
            let config = Config {
                window_rules: case.rules,
                workspace: case.workspaces,
                ..Config::default()
            };
            let actual = resolve(
                &config,
                case.query,
                case.focused_output,
                |name| OUTPUTS.iter().position(|output| *output == name),
                |idx| case.focused_workspaces[idx],
            );
            assert_eq!(actual, case.expected, "{}", case.name);
        }
    }
}
