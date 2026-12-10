// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Optional `river-workspace-v1` projection.
//!
//! tailrace's dynamic workspace lists remain the source of truth; this module
//! mirrors them into one workspace group per output and consumes the activate
//! and assign requests clients send back. Every request and state change is
//! made from the manage sequence: events only queue intents, and the
//! projection is reconciled after the layout pass has merged, pruned and
//! settled the internal lists. Without the global the whole module is inert.

use wayland_client::{Dispatch, Proxy};

use crate::app::AppData;
use crate::river::river_output_v1::RiverOutputV1;
use crate::river::river_workspace_group_v1::{self, RiverWorkspaceGroupV1};
use crate::river::river_workspace_manager_v1::RiverWorkspaceManagerV1;
use crate::river::river_workspace_v1::{self, RiverWorkspaceV1};
use crate::types::{Workspace, WorkspaceId};
use crate::wm::WindowManager;

/// `river_workspace_v1.capabilities.activate | assign`: a workspace can be
/// activated and assigned, but never deactivated, removed or created by a
/// client.
fn workspace_capabilities() -> river_workspace_v1::Capabilities {
    river_workspace_v1::Capabilities::Activate | river_workspace_v1::Capabilities::Assign
}

fn workspace_capability_bits() -> u32 {
    u32::from(workspace_capabilities())
}

/// A group offers no capabilities: `create_workspace` requests are ignored.
fn group_capabilities() -> river_workspace_group_v1::Capabilities {
    river_workspace_group_v1::Capabilities::empty()
}

fn workspace_state(active: bool) -> river_workspace_v1::State {
    if active {
        river_workspace_v1::State::Active
    } else {
        river_workspace_v1::State::empty()
    }
}

/// The human-readable name: the configured label for a named workspace and the
/// 1-based position for an unnamed one (the tail included).
pub(crate) fn workspace_name(workspace: &Workspace, position: usize) -> String {
    match &workspace.name {
        Some(name) => name.clone(),
        None => (position + 1).to_string(),
    }
}

/// The identifier is fixed at creation: a named workspace's configured label,
/// or null for an unnamed workspace. A reload that un-names a workspace must
/// destroy and recreate its object rather than keep a stale identifier.
pub(crate) fn workspace_identifier(workspace: &Workspace) -> Option<String> {
    workspace.name.clone()
}

/// Coordinates are a 1D sequence in list order: axis 0 is always zero and the
/// second axis is the 0-based position. Encoded as native-endian u32s, as the
/// Wayland array argument carries raw bytes.
pub(crate) fn workspace_coordinates(position: usize) -> Vec<u8> {
    [0u32, position as u32]
        .into_iter()
        .flat_map(u32::to_ne_bytes)
        .collect()
}

/// One workspace object and what the compositor was last told about it.
struct WorkspaceState {
    id: WorkspaceId,
    proxy: RiverWorkspaceV1,
    /// Identifier the object was created with; immutable for its lifetime.
    identifier: Option<String>,
    sent_capabilities: u32,
    sent_name: Option<String>,
    sent_coordinates: Option<Vec<u8>>,
    /// `None` means the protocol default (empty state) is assumed.
    sent_state: Option<u32>,
}

impl WorkspaceState {
    fn new(
        id: WorkspaceId,
        proxy: RiverWorkspaceV1,
        identifier: Option<String>,
        name: String,
    ) -> WorkspaceState {
        WorkspaceState {
            id,
            proxy,
            identifier,
            sent_capabilities: workspace_capability_bits(),
            sent_name: Some(name),
            sent_coordinates: None,
            sent_state: Some(0),
        }
    }
}

/// One workspace group per output, created and destroyed inside the manage
/// sequence.
pub(crate) struct GroupState {
    pub(crate) output: RiverOutputV1,
    pub(crate) group: RiverWorkspaceGroupV1,
    workspaces: Vec<WorkspaceState>,
}

/// A protocol request waiting for the next manage sequence. Requests never
/// mutate workspace state directly: the compositor follows them with
/// `manage_start`, and only that sequence applies them.
enum Intent {
    Activate(WorkspaceId),
    Assign(WorkspaceId, RiverWorkspaceGroupV1),
}

#[derive(Default)]
pub struct WorkspaceProtocol {
    pub manager: Option<RiverWorkspaceManagerV1>,
    pub(crate) groups: Vec<GroupState>,
    pending: Vec<Intent>,
}

impl WorkspaceProtocol {
    /// Whether a request is waiting for the next manage sequence. The manage
    /// loop checks this before ending an interaction that would otherwise
    /// consume the intent without a layout pass.
    pub(crate) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    fn workspace_id(&self, proxy: &RiverWorkspaceV1) -> Option<WorkspaceId> {
        self.groups
            .iter()
            .flat_map(|group| &group.workspaces)
            .find(|workspace| &workspace.proxy == proxy)
            .map(|workspace| workspace.id)
    }

    fn group_output(&self, group: &RiverWorkspaceGroupV1) -> Option<RiverOutputV1> {
        self.groups
            .iter()
            .find(|state| &state.group == group)
            .map(|state| state.output.clone())
    }

    fn queue_activate(&mut self, proxy: &RiverWorkspaceV1) {
        if let Some(id) = self.workspace_id(proxy) {
            self.pending.push(Intent::Activate(id));
        }
    }

    fn queue_assign(&mut self, proxy: &RiverWorkspaceV1, group: &RiverWorkspaceGroupV1) {
        if let Some(id) = self.workspace_id(proxy) {
            self.pending.push(Intent::Assign(id, group.clone()));
        }
    }
}

/// One workspace as the protocol should see it after the pass settles.
struct DesiredWorkspace {
    id: WorkspaceId,
    name: String,
    identifier: Option<String>,
    coordinates: Vec<u8>,
    state: u32,
}

struct DesiredOutput {
    river_output: RiverOutputV1,
    workspaces: Vec<DesiredWorkspace>,
}

fn desired_outputs(wm: &WindowManager) -> Vec<DesiredOutput> {
    wm.outputs
        .iter()
        .filter(|output| !output.is_removed)
        .map(|output| DesiredOutput {
            river_output: output.river_output.clone(),
            workspaces: output
                .workspace_list
                .iter()
                .enumerate()
                .map(|(position, workspace)| DesiredWorkspace {
                    id: workspace.id,
                    name: workspace_name(workspace, position),
                    identifier: workspace_identifier(workspace),
                    coordinates: workspace_coordinates(position),
                    // `active` is the output's focused workspace, independent
                    // of which output holds global keyboard focus.
                    state: u32::from(workspace.id == output.focused_workspace),
                })
                .collect(),
        })
        .collect()
}

/// Apply queued requests at the start of a manage sequence. Assignments run
/// before activations, so a move-then-activate batch has a defined result even
/// when the activate event was delivered first.
///
/// Returns true when workspace state changed and a layout pass is needed.
pub(crate) fn apply_intents(wm: &mut WindowManager, protocol: &mut WorkspaceProtocol) -> bool {
    if protocol.manager.is_none() || protocol.pending.is_empty() {
        return false;
    }
    let intents = std::mem::take(&mut protocol.pending);
    let mut changed = false;

    for intent in &intents {
        let Intent::Assign(id, group) = intent else {
            continue;
        };
        let Some(target_output) = protocol.group_output(group) else {
            continue;
        };
        let Some((source_output_idx, source_workspace_idx)) = wm.locate_workspace(*id) else {
            continue;
        };
        let Some(target_idx) = wm
            .outputs
            .iter()
            .position(|output| !output.is_removed && output.river_output == target_output)
        else {
            continue;
        };
        if wm
            .move_workspace_to_output((source_output_idx, source_workspace_idx), target_idx)
            .is_some()
        {
            // An assigned workspace is not focused; the target keeps its own
            // focused workspace. Do not prune here: a later activation in the
            // same batch must still be able to focus the moved workspace. The
            // layout pass settles the lists after all intents have run.
            changed = true;
        }
    }

    for intent in &intents {
        let Intent::Activate(id) = intent else {
            continue;
        };
        let Some((output_idx, workspace_idx)) = wm.locate_workspace(*id) else {
            continue;
        };
        if wm.outputs[output_idx].is_removed {
            continue;
        }
        let previous = wm.focused_workspace_id();
        if previous != Some(*id) {
            wm.previous_workspace = previous;
        }
        wm.focused_output_idx = Some(output_idx);
        wm.outputs[output_idx].set_focused_workspace_idx(workspace_idx);
        // Activation is not a pointer command: it must not warp the cursor.
        wm.needs_pointer_warp = false;
        // Even when the workspace was already active, the layout pass is what
        // restores its remembered window focus.
        changed = true;
    }

    changed
}

/// Reconcile the protocol objects with the settled workspace state.
///
/// Runs only from the manage sequence, after `layout::apply` has merged,
/// pruned and re-tailed the internal lists. Creation, updates and destruction
/// all happen here; repeated passes only publish values that changed.
pub(crate) fn sync(
    wm: &WindowManager,
    protocol: &mut WorkspaceProtocol,
    qh: &wayland_client::QueueHandle<AppData>,
) {
    let Some(manager) = protocol.manager.as_ref() else {
        return;
    };
    let desired = desired_outputs(wm);

    // Create groups for outputs that do not have one yet. A group is
    // associated with its river output before any workspace is created in it.
    for output in &desired {
        let exists = protocol
            .groups
            .iter()
            .any(|group| group.output == output.river_output);
        if exists {
            continue;
        }
        let group = manager.create_workspace_group(group_capabilities(), qh, ());
        group.output_add(&output.river_output);
        protocol.groups.push(GroupState {
            output: output.river_output.clone(),
            group,
            workspaces: Vec::new(),
        });
    }

    // Destroy groups whose output is gone. Workspaces that survived the output
    // removal are assigned to their new output's group first: destroying a
    // group would destroy every object still in it.
    let mut group_idx = 0;
    while group_idx < protocol.groups.len() {
        let live = desired
            .iter()
            .any(|output| output.river_output == protocol.groups[group_idx].output);
        if live {
            group_idx += 1;
            continue;
        }
        let mut removed = protocol.groups.remove(group_idx);
        for workspace in removed.workspaces.drain(..) {
            let target = desired
                .iter()
                .position(|output| output.workspaces.iter().any(|ws| ws.id == workspace.id));
            if let Some(target_idx) = target
                && let Some(group_idx) = protocol
                    .groups
                    .iter()
                    .position(|group| group.output == desired[target_idx].river_output)
            {
                workspace.proxy.assign(&protocol.groups[group_idx].group);
                protocol.groups[group_idx].workspaces.push(workspace);
            }
        }
        removed.group.destroy();
    }

    // Move workspace objects between live groups (an explicit output move or a
    // same-name output taking its home workspaces back) and destroy the ones
    // whose workspace no longer exists.
    for group_idx in 0..protocol.groups.len() {
        let group_output = protocol.groups[group_idx].output.clone();
        let mut workspace_idx = 0;
        while workspace_idx < protocol.groups[group_idx].workspaces.len() {
            let id = protocol.groups[group_idx].workspaces[workspace_idx].id;
            let target = desired
                .iter()
                .position(|output| output.workspaces.iter().any(|ws| ws.id == id));
            let in_place =
                target.is_some_and(|target_idx| desired[target_idx].river_output == group_output);
            if in_place {
                workspace_idx += 1;
                continue;
            }
            let workspace = protocol.groups[group_idx].workspaces.remove(workspace_idx);
            match target {
                Some(target_idx) => {
                    if let Some(target_group_idx) = protocol
                        .groups
                        .iter()
                        .position(|group| group.output == desired[target_idx].river_output)
                    {
                        workspace
                            .proxy
                            .assign(&protocol.groups[target_group_idx].group);
                        protocol.groups[target_group_idx].workspaces.push(workspace);
                    }
                }
                None => workspace.proxy.destroy(),
            }
        }
    }

    // Create missing objects and publish changed values only.
    for output in &desired {
        let group_idx = protocol
            .groups
            .iter()
            .position(|group| group.output == output.river_output)
            .expect("every live output has a group after reconciliation");
        for workspace in &output.workspaces {
            let existing = protocol.groups[group_idx]
                .workspaces
                .iter()
                .position(|state| state.id == workspace.id);
            let workspace_idx = match existing {
                Some(idx)
                    if protocol.groups[group_idx].workspaces[idx].identifier
                        == workspace.identifier =>
                {
                    idx
                }
                Some(idx) => {
                    // The identifier is fixed for the object's lifetime. A
                    // reload that un-names the workspace rebuilds the object;
                    // the internal `WorkspaceId` stays the same.
                    let old = protocol.groups[group_idx].workspaces.remove(idx);
                    old.proxy.destroy();
                    let proxy = protocol.groups[group_idx].group.create_workspace(
                        workspace.identifier.clone(),
                        workspace.name.clone(),
                        workspace_capabilities(),
                        qh,
                        (),
                    );
                    let state = WorkspaceState::new(
                        workspace.id,
                        proxy,
                        workspace.identifier.clone(),
                        workspace.name.clone(),
                    );
                    protocol.groups[group_idx].workspaces.insert(idx, state);
                    idx
                }
                None => {
                    let proxy = protocol.groups[group_idx].group.create_workspace(
                        workspace.identifier.clone(),
                        workspace.name.clone(),
                        workspace_capabilities(),
                        qh,
                        (),
                    );
                    let state = WorkspaceState::new(
                        workspace.id,
                        proxy,
                        workspace.identifier.clone(),
                        workspace.name.clone(),
                    );
                    protocol.groups[group_idx].workspaces.push(state);
                    protocol.groups[group_idx].workspaces.len() - 1
                }
            };

            let state = &mut protocol.groups[group_idx].workspaces[workspace_idx];
            if state.sent_name.as_deref() != Some(workspace.name.as_str()) {
                state.proxy.set_name(workspace.name.clone());
                state.sent_name = Some(workspace.name.clone());
            }
            if state.sent_coordinates.as_ref() != Some(&workspace.coordinates) {
                state.proxy.set_coordinates(workspace.coordinates.clone());
                state.sent_coordinates = Some(workspace.coordinates.clone());
            }
            if state.sent_state != Some(workspace.state) {
                state.proxy.set_state(workspace_state(workspace.state != 0));
                state.sent_state = Some(workspace.state);
            }
            let capabilities = workspace_capability_bits();
            if state.sent_capabilities != capabilities {
                state.proxy.set_capabilities(workspace_capabilities());
                state.sent_capabilities = capabilities;
            }
        }
    }
}

impl Dispatch<RiverWorkspaceGroupV1, ()> for AppData {
    fn event(
        _state: &mut Self,
        _proxy: &RiverWorkspaceGroupV1,
        event: <RiverWorkspaceGroupV1 as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
    ) {
        use river_workspace_group_v1::Event;
        // tailrace never grants `create_workspace`, so the request is ignored.
        match event {
            Event::CreateWorkspaceRequested { .. } => {}
        }
    }
}

impl Dispatch<RiverWorkspaceV1, ()> for AppData {
    fn event(
        state: &mut Self,
        proxy: &RiverWorkspaceV1,
        event: <RiverWorkspaceV1 as Proxy>::Event,
        _data: &(),
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
    ) {
        use river_workspace_v1::Event;
        match event {
            // Queued as intents: the compositor follows the request with
            // manage_start, and that manage sequence applies them.
            Event::ActivateRequested => state.workspace_protocol.queue_activate(proxy),
            Event::AssignRequested { group } => {
                state.workspace_protocol.queue_assign(proxy, &group)
            }
            // Deactivate and remove were never granted; ignore them.
            Event::DeactivateRequested | Event::RemoveRequested => {}
        }
    }
}

wayland_client::delegate_noop!(AppData: ignore RiverWorkspaceManagerV1);

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(name: Option<&str>) -> Workspace {
        let mut workspace = Workspace::new(WorkspaceId::new(1));
        workspace.name = name.map(Into::into);
        workspace
    }

    #[test]
    fn unnamed_workspaces_use_a_position_name_and_a_null_identifier() {
        let workspace = workspace(None);
        assert_eq!(workspace_name(&workspace, 0), "1");
        assert_eq!(workspace_name(&workspace, 4), "5");
        assert_eq!(workspace_identifier(&workspace), None);
    }

    #[test]
    fn named_workspaces_use_their_configured_label_as_name_and_identifier() {
        let workspace = workspace(Some("browser"));
        assert_eq!(workspace_name(&workspace, 3), "browser");
        assert_eq!(workspace_identifier(&workspace), Some("browser".into()));
    }

    #[test]
    fn coordinates_encode_the_zero_based_position_on_the_second_axis() {
        let decode = |position: usize| {
            let bytes = workspace_coordinates(position);
            let (chunks, _) = bytes.as_chunks::<4>();
            chunks
                .iter()
                .map(|chunk| u32::from_ne_bytes(*chunk))
                .collect::<Vec<_>>()
        };
        assert_eq!(decode(0), vec![0, 0]);
        assert_eq!(decode(3), vec![0, 3]);
    }
}
