# tailrace

tailrace is a river window manager that arranges tiled windows in a horizontal scrolling strip per workspace, with floating windows outside the strip.

## Layout

**Column**:
One slot in a workspace's scrolling strip; the unit the strip scrolls and that a **Proportion** sizes.
_Avoid_: Stack, tile

**Slot**:
The area the layout assigns to one **Column** in the strip.
_Avoid_: Cell, frame

**Proportion**:
A tiled window's requested fraction of the strip's available width; 1.0 fills the width available to a **Column**.
_Avoid_: Width, ratio, size

**Fixed preset**:
A **Column** width requested in pixels instead of as a **Proportion**; the layout caps it at the widest **Column**.
_Avoid_: Absolute width

**Layout anchor**:
A one-pass position for the focused **Column** that makes a **Window move** visible; it is not a persistent scroll offset.
_Avoid_: Scrolling cursor, placement rect

**Window move**:
Swapping the focused window with its adjacent window along the strip; focus follows and the strip re-anchors so the move is visible.
_Avoid_: Shift, reorder

## Window states

**Maximized column**:
A **Column** shown at the full available strip width while retaining its underlying **Proportion** for restoration.
_Avoid_: Maximized, full width

**Maximized to edges**:
A window made to cover the workspace's usable area without changing its **Column**'s width, so its neighbours do not move.
_Avoid_: Maximized, fullscreen

**Fullscreen**:
The window-manager state in which a window fills its output, independent of its **Column** and **Proportion**. A background fullscreen window reports the state but keeps the WM's own geometry until it is globally focused.
_Avoid_: Maximized

**Fullscreen handoff**:
The compositor-side fullscreen state (`river_window_v1.fullscreen`) requested for the globally focused **Fullscreen** window; the compositor then owns its geometry and clipping. It is latched: losing focus does not revoke it, and clearing **Fullscreen** exits it.
_Avoid_: Fullscreen state

**Floating window**:
A window outside the strip with its own position and size; it takes no space in the strip.
_Avoid_: Floating tile

**Off-screen window**:
A window still in its **Column** in a strip but outside the visible viewport.
_Avoid_: Hidden window, scratchpad window

**Scratchpad**:
The single global collection of **Scratchpad windows**.
_Avoid_: Scratch workspace, hidden workspace

**Scratchpad window**:
A managed window outside every strip. It is either hidden in the **Scratchpad**, or shown as a **Floating window** on the focused workspace.
_Avoid_: Hidden window, scratch window, scratchpad tile

**Stash**:
Moving a window into the **Scratchpad**, removing it from its strip.
_Avoid_: Hide, minimize

**Show**:
Making the next hidden **Scratchpad window** a **Floating window** on the focused workspace and focusing it.
_Avoid_: Restore, unhide

**Retract**:
Hiding the shown **Scratchpad window** back into the **Scratchpad** and restoring the previous focus.
_Avoid_: Hide, minimize

## Workspaces

**Workspace**:
A dynamically created collection of windows with a layout and an optional name, identified by a session-stable `WorkspaceId`. Positions in an output's list are not identities.
_Avoid_: Slot, desktop

**Workspace name**:
A globally unique optional label from `[[workspace]]`, bound to one **Workspace** for its lifetime. It survives emptiness and is only removed by config reload.
_Avoid_: Alias, slot name

**Tail**:
The single unnamed, empty **Workspace** at the end of an output's list. A window placed on it consumes it as an ordinary workspace and appends a new tail.
_Avoid_: Empty slot, spare workspace

**Home output**:
The output a **Workspace** calls home, set at creation from its preferred output or the output it was created on. Only an explicit move or protocol `assign` changes it for a named workspace; an unnamed workspace adopts the output where a window is created on it or moved onto it. Removal and restore never rewrite it, so a returning output takes its home workspaces back.
_Avoid_: Preferred output

## Configuration

**Window rule**:
A configuration entry matched against a window when it is first mapped; it can set its **Floating window** state, workspace, output, width, width bounds, or **Scratchpad** membership.
_Avoid_: Matcher
