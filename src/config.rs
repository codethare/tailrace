// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::io;
use std::path::{Path, PathBuf};

use serde::de::Error as _;

use crate::actions::KeybindingAction;
use crate::keybinding::{default_keybindings, default_pointer_bindings};
use crate::types::{ColumnWidth, Config, WorkspaceTarget};

/// Candidate config paths, in order: `$XDG_CONFIG_HOME/tailrace/config.toml`,
/// `$HOME/.config/tailrace/config.toml`.
fn config_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        paths.push(PathBuf::from(xdg).join("tailrace").join("config.toml"));
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        paths.push(
            PathBuf::from(home)
                .join(".config")
                .join("tailrace")
                .join("config.toml"),
        );
    }
    paths
}

/// A tiled width is a fraction of the strip. Zero, negative, above full width
/// and non-finite values cannot produce sensible geometry; reject them at the
/// source instead of clamping silently.
fn validate_tiled_width(field: &str, value: f32) -> Result<(), toml::de::Error> {
    if !value.is_finite() || value <= 0.0 || value > 1.0 {
        return Err(toml::de::Error::custom(format!(
            "{field} = {value} must be finite and in (0, 1]"
        )));
    }
    Ok(())
}

fn parse(content: &str) -> Result<Config, toml::de::Error> {
    let mut config: Config = toml::from_str(content)?;
    validate_tiled_width("default_window_width", config.default_window_width)?;
    for (idx, preset) in config.preset_column_widths.iter().enumerate() {
        match *preset {
            ColumnWidth::Proportion(proportion) => {
                validate_tiled_width(&format!("preset_column_widths[{idx}]"), proportion)?;
            }
            ColumnWidth::Fixed(px) if px <= 0 => {
                return Err(toml::de::Error::custom(format!(
                    "preset_column_widths[{idx}] = {px} must be greater than zero"
                )));
            }
            ColumnWidth::Fixed(_) => {}
        }
    }
    // Workspace numbers are 1-based positions in the live list. There is no
    // upper bound (a number past the end clamps to the trailing workspace in
    // the action/rule layer), but zero is not a workspace.
    for (idx, rule) in config.window_rules.iter().enumerate() {
        if let Some(WorkspaceTarget::Number(number)) = rule.open_on_workspace
            && number == 0
        {
            return Err(toml::de::Error::custom(format!(
                "window_rules[{idx}].open_on_workspace = 0 is not a workspace (positions are 1-based)"
            )));
        }
        if let Some(width) = rule.default_window_width {
            validate_tiled_width(&format!("window_rules[{idx}].default_window_width"), width)?;
        }
        // Zero means "no bound", as in river's dimensions hint; a negative
        // bound is a typo and would make the layout arithmetic meaningless.
        if let Some(min) = rule.min_width
            && min < 0
        {
            return Err(toml::de::Error::custom(format!(
                "window_rules[{idx}].min_width = {min} must not be negative"
            )));
        }
        if let Some(max) = rule.max_width
            && max < 0
        {
            return Err(toml::de::Error::custom(format!(
                "window_rules[{idx}].max_width = {max} must not be negative"
            )));
        }
        // A minimum wider than the maximum cannot be honoured: the layout lets
        // the minimum win, so the maximum would be silently ignored.
        if let (Some(min), Some(max)) = (rule.min_width, rule.max_width)
            && min > max
        {
            return Err(toml::de::Error::custom(format!(
                "window_rules[{idx}].min_width = {min} is greater than max_width = {max}"
            )));
        }
    }
    // A workspace name is only meaningful once `[[workspace]]` declares it, so
    // a name that nothing defines (a typo, or a renamed workspace) is an error
    // in a rule or a binding rather than a silent no-op.
    for (idx, workspace) in config.workspace.iter().enumerate() {
        if workspace.name.is_empty() {
            return Err(toml::de::Error::custom(format!(
                "workspace[{idx}].name must not be empty"
            )));
        }
        if config.workspace[..idx]
            .iter()
            .any(|other| other.name == workspace.name)
        {
            return Err(toml::de::Error::custom(format!(
                "workspace[{idx}].name = \"{}\" is declared twice",
                workspace.name
            )));
        }
    }
    for (idx, rule) in config.window_rules.iter().enumerate() {
        if let Some(WorkspaceTarget::Name(name)) = &rule.open_on_workspace
            && config.workspace.iter().all(|w| &w.name != name)
        {
            return Err(toml::de::Error::custom(format!(
                "window_rules[{idx}].open_on_workspace = \"{name}\" is not a declared workspace"
            )));
        }
    }
    for (idx, binding) in config.keybindings.iter().enumerate() {
        match &binding.action {
            KeybindingAction::SetWindowWidth(proportion) => {
                validate_tiled_width(&format!("keybindings[{idx}].action"), *proportion)?;
            }
            KeybindingAction::AdjustWindowWidth(increment) if !increment.is_finite() => {
                return Err(toml::de::Error::custom(format!(
                    "keybindings[{idx}].action.adjust_window_width = {increment} must be finite"
                )));
            }
            _ => {}
        }
        // A numeric workspace target is a 1-based position, exactly like
        // `window_rules.open_on_workspace`: zero would silently resolve to a
        // no-op.
        match &binding.action {
            KeybindingAction::FocusWorkspaceNumber(0) => {
                return Err(toml::de::Error::custom(format!(
                    "keybindings[{idx}].action.focus_workspace_number = 0 is not a workspace (positions are 1-based)"
                )));
            }
            KeybindingAction::MoveWindowToWorkspaceNumber(0) => {
                return Err(toml::de::Error::custom(format!(
                    "keybindings[{idx}].action.move_window_to_workspace_number = 0 is not a workspace (positions are 1-based)"
                )));
            }
            _ => {}
        }
        let name = match &binding.action {
            KeybindingAction::FocusWorkspaceName(name)
            | KeybindingAction::MoveWindowToWorkspaceName(name) => name,
            _ => continue,
        };
        if config.workspace.iter().all(|w| &w.name != name) {
            return Err(toml::de::Error::custom(format!(
                "keybindings[{idx}] refers to \"{name}\", which `[[workspace]]` does not declare"
            )));
        }
    }
    // Empty binding lists fall back to the built-in defaults (rill-ed
    // behavior); window_rules and spawn_at_startup default to empty.
    if config.keybindings.is_empty() {
        config.keybindings = default_keybindings();
    }
    if config.pointer_bindings.is_empty() {
        config.pointer_bindings = default_pointer_bindings();
    }
    Ok(config)
}

fn read(path: &Path) -> Result<Config, io::Error> {
    let content = std::fs::read_to_string(path)?;
    parse(&content).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Load config from the first candidate path that exists. Falls back to
/// defaults when no file is found. Parse errors propagate so the caller can
/// exit loudly.
pub fn load(explicit: Option<&Path>) -> Result<Config, io::Error> {
    if let Some(path) = explicit {
        return read(path);
    }
    for path in config_paths() {
        match read(&path) {
            Ok(config) => return Ok(config),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(default_config())
}

/// Reload config. `Err` carries the read or parse error so the caller can
/// report it; `ErrorKind::NotFound` means there is no config file, which is
/// not an error worth interrupting the user for.
pub fn reload(explicit: Option<&Path>) -> Result<Config, io::Error> {
    if let Some(path) = explicit {
        return read(path);
    }
    for path in config_paths() {
        match read(&path) {
            Ok(config) => return Ok(config),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no tailrace config file found",
    ))
}

pub fn default_config() -> Config {
    Config {
        keybindings: default_keybindings(),
        pointer_bindings: default_pointer_bindings(),
        ..Config::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::KeybindingAction;

    #[test]
    fn default_config_has_bindings() {
        let config = default_config();
        assert!(config.keybindings.len() > 50);
        assert!(
            config
                .keybindings
                .iter()
                .any(|kb| kb.action == KeybindingAction::CloseWindow)
        );
        assert_eq!(config.pointer_bindings.len(), 2);
    }

    #[test]
    fn parse_empty_falls_back_to_default_bindings() {
        let config = parse("").unwrap();
        assert_eq!(config.keybindings.len(), default_keybindings().len());
        assert_eq!(config.pointer_bindings, default_pointer_bindings());
        assert!(config.window_rules.is_empty());
    }

    #[test]
    fn parse_user_bindings_override_defaults() {
        let config =
            parse("[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = \"exit\"\n").unwrap();
        assert_eq!(config.keybindings.len(), 1);
        assert_eq!(config.keybindings[0].action, KeybindingAction::Exit);
        // Pointer bindings still default when omitted.
        assert_eq!(config.pointer_bindings.len(), 2);
    }

    #[test]
    fn parse_error_is_reported() {
        assert!(parse("vertical_gap = \"nine\"").is_err());
    }

    /// Serde ignores unknown fields by default, so a typo'd toggle
    /// (`focus_folows_pointer`) would be silently dropped and the user would
    /// never know the setting didn't apply. Unknown keys must be loud.
    #[test]
    fn unknown_keys_are_rejected() {
        assert!(parse("focus_folows_pointer = true").is_err());
        assert!(parse("border = { widht = 3 }").is_err());
        assert!(parse("[[keybindings]]\nkey = \"x\"\nmodifers = []\naction = \"exit\"\n").is_err());
        assert!(parse("[[pointer_bindings]]\nbuton = \"middle\"\nmodifiers = []\naction = \"move_window\"\n").is_err());
        assert!(parse("[[window_rules]]\napp_id = \"x\"\nfloatng = true\n").is_err());
    }

    #[test]
    fn workspace_numbers_are_one_based_with_no_upper_bound() {
        let rule = |number: i32| {
            format!("[[window_rules]]\napp_id = \"x\"\nopen_on_workspace = {number}\n")
        };
        assert!(parse(&rule(0)).is_err(), "workspace numbers are 1-based");
        assert!(parse(&rule(1)).is_ok());
        assert!(parse(&rule(10)).is_ok());
        assert!(
            parse(&rule(11)).is_ok(),
            "dynamic positions have no ten-workspace cap"
        );
        assert!(parse(&rule(999)).is_ok());
    }

    /// Numeric workspace bindings are 1-based positions too; zero must be
    /// rejected at parse time with an error naming the key, not become a
    /// silent no-op.
    #[test]
    fn numeric_workspace_bindings_reject_zero() {
        let binding = |action: &str| {
            format!("[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = {{ {action} }}\n")
        };

        let err =
            parse(&binding("focus_workspace_number = 0")).expect_err("zero is not a workspace");
        assert!(
            err.to_string().contains("focus_workspace_number"),
            "the error must name the key: {err}"
        );
        let err = parse(&binding("move_window_to_workspace_number = 0"))
            .expect_err("zero is not a workspace");
        assert!(
            err.to_string().contains("move_window_to_workspace_number"),
            "the error must name the key: {err}"
        );
        assert!(parse(&binding("focus_workspace_number = 1")).is_ok());
        assert!(parse(&binding("move_window_to_workspace_number = 10")).is_ok());
        assert!(
            parse(&binding("move_window_to_workspace_number = 11")).is_ok(),
            "positions have no upper bound"
        );
    }

    /// Workspace names are declared by `[[workspace]]`; a binding or a rule
    /// that names an undeclared one is a typo (or a renamed workspace) and must
    /// be loud rather than a silent no-op.
    #[test]
    fn workspaces_are_validated() {
        let declare = "[[workspace]]\nname = \"chat\"\n";
        assert!(parse(declare).is_ok(), "output is optional");
        assert!(parse("[[workspace]]\nname = \"chat\"\noutput = \"DP-2\"\n").is_ok());
        assert!(
            parse("[[workspace]]\nname = \"chat\"\nslot = 3\n").is_err(),
            "slot is gone: names are labels, not fixed-slot selectors"
        );
        assert!(
            parse("[[workspace]]\nname = \"\"\n").is_err(),
            "a name must not be empty"
        );
        assert!(
            parse(&format!("{declare}{declare}")).is_err(),
            "a name may only be declared once"
        );
        assert!(
            parse(&format!(
                "{declare}[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = {{ focus_workspace_name = \"chat\" }}\n"
            ))
            .is_ok()
        );
        assert!(
            parse("[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = {{ focus_workspace_name = \"cht\" }}\n")
                .is_err(),
            "an undeclared binding name"
        );
        assert!(
            parse("[[window_rules]]\napp_id = \"x\"\nopen_on_workspace = \"cht\"\n").is_err(),
            "an undeclared rule name"
        );
        assert!(
            parse(&format!(
                "{declare}[[window_rules]]\napp_id = \"x\"\nopen_on_workspace = \"chat\"\n"
            ))
            .is_ok()
        );
        // A number still means a positional workspace.
        assert!(parse("[[window_rules]]\napp_id = \"x\"\nopen_on_workspace = 3\n").is_ok());
    }

    /// A rule cannot ask for a minimum wider than its maximum: the layout lets
    /// the minimum win, so the pair would silently ignore the maximum.
    #[test]
    fn contradictory_content_width_bounds_are_rejected() {
        let rule = |min: i32, max: i32| {
            format!("[[window_rules]]\napp_id = \"x\"\nmin_width = {min}\nmax_width = {max}\n")
        };
        assert!(parse(&rule(300, 900)).is_ok());
        assert!(
            parse(&rule(900, 900)).is_ok(),
            "equal bounds are satisfiable"
        );
        assert!(parse(&rule(900, 300)).is_err());

        // Either bound on its own is fine.
        assert!(parse("[[window_rules]]\napp_id = \"x\"\nmin_width = 900\n").is_ok());
        assert!(parse("[[window_rules]]\napp_id = \"x\"\nmax_width = 300\n").is_ok());
    }

    /// Zero means "no bound" (as in river's dimensions hint), so only negative
    /// width bounds are rejected.
    #[test]
    fn negative_content_width_bounds_are_rejected() {
        for field in ["min_width", "max_width"] {
            assert!(
                parse(&format!("[[window_rules]]\napp_id = \"x\"\n{field} = -1\n")).is_err(),
                "negative rule {field}"
            );
            assert!(
                parse(&format!("[[window_rules]]\napp_id = \"x\"\n{field} = 0\n")).is_ok(),
                "zero rule {field} means no bound"
            );
            assert!(
                parse(&format!("[[window_rules]]\napp_id = \"x\"\n{field} = 1\n")).is_ok(),
                "positive rule {field}"
            );
        }
    }

    /// A tiled width is a fraction of the strip, so zero, negative, above
    /// full width and non-finite values have no sensible geometry.
    #[test]
    fn tiled_widths_must_be_finite_and_within_one() {
        for value in ["0.0", "-0.1", "1.1", "nan", "inf", "-inf"] {
            assert!(
                parse(&format!("default_window_width = {value}")).is_err(),
                "top-level default_window_width = {value}"
            );
            assert!(
                parse(&format!(
                    "[[window_rules]]\napp_id = \"x\"\ndefault_window_width = {value}\n"
                ))
                .is_err(),
                "rule default_window_width = {value}"
            );
            assert!(
                parse(&format!(
                    "preset_column_widths = [{{ proportion = {value} }}]"
                ))
                .is_err(),
                "preset proportion = {value}"
            );
        }
        assert!(parse("default_window_width = 1.0").is_ok());
        assert!(parse("default_window_width = 0.001").is_ok());

        for action in [
            "{ set_window_width = 0.0 }",
            "{ set_window_width = 1.1 }",
            "{ set_window_width = nan }",
            "{ adjust_window_width = nan }",
            "{ adjust_window_width = inf }",
        ] {
            let binding =
                format!("[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = {action}\n");
            assert!(parse(&binding).is_err(), "action = {action}");
        }
        assert!(
            parse(
                "[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = { set_window_width = 1.0 }\n"
            )
            .is_ok()
        );
        assert!(
            parse(
                "[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = { adjust_window_width = 2.0 }\n"
            )
            .is_ok(),
            "an increment may exceed one; the action saturates"
        );
    }

    /// Fixed presets are pixels, so any positive width is valid; zero and
    /// negative widths are not. Proportions are validated with the other
    /// tiled widths above.
    #[test]
    fn fixed_presets_must_be_positive() {
        assert!(parse("preset_column_widths = [{ fixed = 1280 }]").is_ok());
        assert!(parse("preset_column_widths = [{ fixed = 1 }]").is_ok());
        assert!(parse("preset_column_widths = [{ fixed = 0 }]").is_err());
        assert!(parse("preset_column_widths = [{ fixed = -1 }]").is_err());
    }

    /// Layout overrides are a three-state per-binding value plus an optional
    /// global index. Omitted fields must leave the setting alone rather than
    /// defaulting to "disabled", and every wrong shape must be loud.
    #[test]
    fn layout_overrides_parse_in_all_three_binding_forms() {
        use crate::types::LayoutOverride;
        let binding = |extra: &str| {
            format!("[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = \"exit\"\n{extra}")
        };

        // Omitted everywhere: no global pin, inherit per binding.
        let config = parse(&binding("")).unwrap();
        assert_eq!(config.keybindings_layout_override, None);
        assert_eq!(
            config.keybindings[0].layout_override,
            LayoutOverride::Inherit
        );

        // Explicit inherit is the same as omitting the field.
        let config = parse(&binding("layout_override = \"inherit\"\n")).unwrap();
        assert_eq!(
            config.keybindings[0].layout_override,
            LayoutOverride::Inherit
        );

        let config = parse(&binding("layout_override = \"disabled\"\n")).unwrap();
        assert_eq!(
            config.keybindings[0].layout_override,
            LayoutOverride::Disabled
        );

        let config = parse(&binding("layout_override = { index = 3 }\n")).unwrap();
        assert_eq!(
            config.keybindings[0].layout_override,
            LayoutOverride::Index(3)
        );

        // The global index is optional and zero is a valid layout.
        let config = parse("keybindings_layout_override = 1\n").unwrap();
        assert_eq!(config.keybindings_layout_override, Some(1));
        let config = parse(&format!("keybindings_layout_override = 0\n{}", binding(""))).unwrap();
        assert_eq!(config.keybindings_layout_override, Some(0));

        // The index is not checked against the user's layout count:
        // xkbcommon/river bring an out-of-range one back into range.
        let config = parse(&binding("layout_override = { index = 99 }\n")).unwrap();
        assert_eq!(
            config.keybindings[0].layout_override,
            LayoutOverride::Index(99)
        );
        assert!(parse("keybindings_layout_override = 99\n").is_ok());
    }

    #[test]
    fn invalid_layout_overrides_are_rejected() {
        let binding = |extra: &str| {
            format!("[[keybindings]]\nkey = \"x\"\nmodifiers = []\naction = \"exit\"\n{extra}")
        };
        for extra in [
            "layout_override = \"sometimes\"\n",
            "layout_override = true\n",
            "layout_override = -1\n",
            "layout_override = { index = -1 }\n",
            "layout_override = { index = 1.5 }\n",
            "layout_override = { index = \"one\" }\n",
            "layout_override = { indexx = 1 }\n",
            "layout_override = { disabled = true }\n",
        ] {
            assert!(parse(&binding(extra)).is_err(), "{extra}");
        }
        for global in [
            "keybindings_layout_override = -1\n",
            "keybindings_layout_override = 1.5\n",
            "keybindings_layout_override = \"one\"\n",
            "keybindings_layout_override = true\n",
        ] {
            assert!(parse(global).is_err(), "{global}");
        }
    }

    /// Duplicate key/modifier entries are not a config error: the compositor
    /// decides which match fires, and every entry keeps its own override.
    #[test]
    fn duplicate_bindings_keep_their_order_and_overrides() {
        use crate::types::LayoutOverride;
        let config = parse(
            "[[keybindings]]\nkey = \"x\"\nmodifiers = [\"mod4\"]\naction = \"exit\"\n\n\
             [[keybindings]]\nkey = \"x\"\nmodifiers = [\"mod4\"]\naction = \"close_window\"\n\
             layout_override = \"disabled\"\n",
        )
        .unwrap();
        assert_eq!(config.keybindings.len(), 2);
        assert_eq!(config.keybindings[0].action, KeybindingAction::Exit);
        assert_eq!(
            config.keybindings[0].layout_override,
            LayoutOverride::Inherit
        );
        assert_eq!(config.keybindings[1].action, KeybindingAction::CloseWindow);
        assert_eq!(
            config.keybindings[1].layout_override,
            LayoutOverride::Disabled
        );
    }

    /// The shipped example must parse against the schema and produce exactly
    /// the built-in configuration: its non-default examples are commented out.
    /// A hand-maintained copy of the defaults lived here before and had already
    /// drifted (46 of 64 bindings), silently dropping keybindings for anyone
    /// who copied it.
    #[test]
    fn example_config_parses() {
        let content = include_str!("../config.example.toml");
        let config = parse(content).expect("config.example.toml must parse");
        assert_eq!(
            config,
            default_config(),
            "config.example.toml must stay identical to the defaults; keep non-default values commented"
        );
    }

    /// `-c/--config <path>`: the explicit-path branch of load/reload had no
    /// coverage (only the argument parser and `parse` were tested).
    #[test]
    fn explicit_path_loads_and_reloads() {
        let dir = std::env::temp_dir().join(format!("tailrace-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");

        std::fs::write(&path, "vertical_gap = 42\n").unwrap();
        assert_eq!(load(Some(&path)).unwrap().vertical_gap, 42);

        // A broken file is an error for load, and reload hands the error back
        // so the caller can show which line is wrong.
        std::fs::write(&path, "vertical_gap = \"nine\"\n").unwrap();
        assert!(load(Some(&path)).is_err());
        let err = reload(Some(&path)).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("vertical_gap"), "{err}");

        // An explicitly named file that does not exist is reported, not
        // silently replaced by the built-in defaults.
        let missing = dir.join("nope.toml");
        assert_eq!(
            load(Some(&missing)).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(
            reload(Some(&missing)).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
