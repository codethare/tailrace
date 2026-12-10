# 09: Add workspace home and output hotplug merge/restore

**What to build:** Workspaces have a home output. Moving a workspace to another output moves the whole object and updates home; unplugging an output merges its workspaces into the primary output; reconnecting the same output restores its home workspaces and layout.

**Blocked by:** 08 — Add named workspaces, eager creation, tail and numeric positions

**Status:** resolved

- [x] `MoveWorkspaceToOutput` moves the whole workspace, inserts it before the target tail, follows it with focus and updates home; moving the tail is a no-op.
- [x] Output removal merges into the primary surviving output without reordering other outputs; relative order is preserved, empty/unfocused unnamed workspaces prune, and named empties migrate.
- [x] Home is changed only by explicit move/assign; named workspaces stay attached, unnamed workspaces adopt the output where a window is created or moved.
- [x] Same-name output return moves every home workspace back in order, keeps home tags, restores the saved focused workspace when possible, and leaves one tail.
- [x] Nested removals preserve the original home; no surviving output keeps workspaces in the no-output pool; a different output merges by the same rules.
- [x] Focus, previous workspace, overview home and ctl labels follow stable identity rather than moved indices.
