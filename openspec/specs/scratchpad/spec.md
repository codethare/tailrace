# scratchpad Specification

## Purpose

Keep auxiliary managed windows out of the scrolling strip in a single global scratchpad, and show one at a time as a floating window on demand.

## Requirements

### Requirement: Global scratchpad membership

The system SHALL maintain one scratchpad shared by every output and workspace. A scratchpad window SHALL be managed but SHALL NOT belong to any workspace strip while it is stashed. Stashing a window SHALL remove it from its source strip without reserving an empty column; showing it SHALL NOT insert it into a strip.

#### Scenario: Stashing a tiled window reflows the source strip

- **WHEN** the focused tiled window is stashed
- **THEN** it is removed from its workspace's strip, the remaining columns close the gap, and the window is hidden

#### Scenario: Stashing a floating window leaves the strip untouched

- **WHEN** a floating window is stashed
- **THEN** it is hidden and no strip column is removed, added, or resized

#### Scenario: Showing a scratchpad window does not consume strip space

- **WHEN** a stashed window is shown on the focused workspace
- **THEN** it appears as a floating window and the workspace's strip layout is unchanged

### Requirement: Stash eligibility

The system SHALL allow any managed, non-closing window to be stashed. A window already in the scratchpad SHALL NOT be duplicated; if it is currently shown, Stash SHALL retract it instead. Stash with no focused window SHALL be a no-op.

#### Scenario: A closing window is not stashed

- **WHEN** Stash is requested for a window that is already closing
- **THEN** the request has no effect and the normal close path continues

#### Scenario: Stashing a shown scratchpad window retracts it

- **WHEN** Stash is requested for the currently shown scratchpad window
- **THEN** it is retracted and no duplicate scratchpad entry is created

### Requirement: Stash presentation and source strip

Stashing SHALL exit fullscreen, clear maximized-to-edges, and force the window to floating. A window that was already floating SHALL keep its floating rectangle; a tiled window SHALL receive a centered floating rectangle. Stashing SHALL remove the window from MRU and SHALL leave its sticky flag set but dormant.

#### Scenario: Stashing a tiled window forces floating

- **WHEN** a focused tiled window is stashed
- **THEN** it is no longer tiled, has a centered floating rectangle, and is hidden

#### Scenario: Stashing a fullscreen or maximized window clears transient state

- **WHEN** a fullscreen or maximized-to-edges window is stashed
- **THEN** fullscreen and maximized-to-edges are cleared before it is hidden

#### Scenario: Stashing a sticky window keeps it out of sticky migration

- **WHEN** a sticky window is stashed and the focused workspace changes
- **THEN** the stashed window is not moved between workspaces

### Requirement: One shown scratchpad window

The system SHALL keep at most one scratchpad window shown across all outputs and workspaces at a time. With no shown scratchpad window, Show SHALL take the next stashed window, make it floating on the focused workspace and output, and focus it.

#### Scenario: Showing from an empty visible state

- **WHEN** no scratchpad window is shown and the scratchpad is non-empty
- **THEN** the next stashed window is moved to the focused workspace as a floating window and focused

#### Scenario: Showing with an empty scratchpad is a no-op

- **WHEN** no scratchpad window is shown and the scratchpad is empty
- **THEN** the request changes no window, focus, or layout state

### Requirement: Toggle and summon behavior

If a scratchpad window is shown on the focused workspace and output, the toggle SHALL retract it. If it is shown on another workspace or output, the toggle SHALL move it to the focused workspace and output and focus it instead of showing a second window.

#### Scenario: Toggling the shown window retracts it

- **WHEN** the shown scratchpad window is on the focused workspace and output and toggle is requested
- **THEN** the window is hidden back into the scratchpad

#### Scenario: Toggling from another workspace summons the shown window

- **WHEN** a scratchpad window is shown on another workspace or output and toggle is requested
- **THEN** that window is moved to the focused workspace and output, remains the only shown scratchpad window, and is focused

### Requirement: Retract and focus restoration

Retract SHALL hide the shown window. It SHALL restore the focus that preceded Show when that focus still exists on the current workspace and output; otherwise focus SHALL remain where it is.

#### Scenario: Retract restores available prior focus

- **WHEN** the shown scratchpad window is retracted and the prior focus still exists on the current workspace and output
- **THEN** the prior focus is restored

#### Scenario: Retract does not jump to stale prior focus

- **WHEN** the shown scratchpad window is retracted and the prior focus is gone or on another workspace
- **THEN** focus remains on the current workspace without jumping

### Requirement: Scratchpad ordering

Stashing SHALL place a window at the front of the hidden queue. Showing SHALL take the front window. Retracting SHALL place the window at the back of the hidden queue, so repeated show and retract cycles visit every stashed window.

#### Scenario: Multiple stashed windows are reachable

- **WHEN** windows A then B are stashed, and Show and Retract are alternated
- **THEN** B is shown first, then A, and both remain reachable by further cycles

#### Scenario: Stashing while another scratchpad window is shown does not replace it

- **WHEN** a normal window is stashed while another scratchpad window is shown
- **THEN** the new window joins the front of the hidden queue and the shown window remains shown

### Requirement: Scratchpad window events and lifecycle

A stashed window SHALL remain managed and SHALL continue to receive window events. Closed SHALL remove it from the scratchpad and MRU. Title, app_id, and capture-session changes SHALL update its stored state; dimensions events SHALL not change its visibility. Fullscreen and exit-fullscreen requests SHALL be ignored while stashed. A scratchpad window SHALL NOT enter MRU while hidden; showing it SHALL promote it to the front of MRU.

#### Scenario: Closing a hidden scratchpad window removes it

- **WHEN** a stashed window is closed
- **THEN** it is removed from the scratchpad and MRU, and no other window's visibility changes

#### Scenario: Closing a shown scratchpad window falls back safely

- **WHEN** the shown scratchpad window is closed
- **THEN** it is removed and focus falls back without targeting a closed or hidden window

#### Scenario: A hidden window ignores fullscreen requests

- **WHEN** a stashed window requests fullscreen
- **THEN** it remains stashed and, on a later Show, appears as a floating window

#### Scenario: A hidden captured window keeps its capture state

- **WHEN** the capture-session count changes for a stashed window
- **THEN** the stored count is updated and the window remains stashed

### Requirement: Output removal

A stashed scratchpad window SHALL survive output removal. A shown scratchpad window whose output is removed SHALL be retracted into the scratchpad rather than migrated or closed. If no output remains, the scratchpad SHALL be preserved and Show SHALL be a no-op until an output returns.

#### Scenario: A shown scratchpad window is retracted on output removal

- **WHEN** the output showing a scratchpad window is removed
- **THEN** the window is hidden, remains in the scratchpad, and is not closed

#### Scenario: Hidden windows survive losing every output

- **WHEN** the last output is removed
- **THEN** stashed windows remain in the scratchpad and are not closed

### Requirement: Scratchpad visibility in surfaces

The control socket SHALL list stashed windows with a `scratchpad` flag. A stashed window's output/workspace field SHALL be empty. Focusing a stashed window by identifier SHALL show that specific window, retracting any other shown scratchpad window first; focusing a shown scratchpad window SHALL follow the normal focus path. The overview SHALL include shown scratchpad windows and SHALL exclude stashed ones. The overflow indicator SHALL exclude scratchpad windows.

#### Scenario: ctl lists a stashed window with a scratchpad flag

- **WHEN** a window is stashed and the control socket lists windows
- **THEN** the window appears with the `scratchpad` flag and no output/workspace

#### Scenario: ctl focus shows the requested hidden window

- **WHEN** the user focuses a stashed window by identifier through the control socket
- **THEN** that specific window is shown and focused, regardless of queue order

#### Scenario: overview excludes stashed windows

- **WHEN** the overview is opened while windows are stashed
- **THEN** stashed windows have no overview cell, while a shown scratchpad window appears as a floating window

### Requirement: Scratchpad configuration surface

The system SHALL add the keybinding actions `stash_window` and `toggle_scratchpad`, both without payload, and the optional window-rule boolean `scratchpad`. Existing configuration keys and default keybindings SHALL remain unchanged; the new actions SHALL have no default bindings.

#### Scenario: Existing defaults are unchanged

- **WHEN** a configuration does not mention scratchpad actions or rules
- **THEN** all existing keybindings and window rules behave exactly as before

### Requirement: Scratchpad rule behavior

A matching rule with `scratchpad = true` SHALL stash the window when it first maps. For a scratchpad window, `open_on_workspace` and `open_on_output` SHALL NOT establish a home; Show uses the focused workspace and output. Configuration reload SHALL apply new bindings and rules only to windows mapped afterwards; existing scratchpad membership SHALL be unchanged.

#### Scenario: A scratchpad rule hides a window at map time

- **WHEN** a newly mapped window matches a rule with `scratchpad = true`
- **THEN** it joins the scratchpad without occupying a strip column or taking focus

#### Scenario: A scratchpad rule ignores open_on_workspace

- **WHEN** a scratchpad rule also sets `open_on_workspace` or `open_on_output`
- **THEN** the window has no home workspace or output and a later Show uses the focused workspace and output

#### Scenario: Reload does not reclassify existing windows

- **WHEN** the configuration is reloaded with a new scratchpad rule
- **THEN** already-mapped windows keep their current scratchpad membership and the rule applies only to later windows
