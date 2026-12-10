# 08: Add named workspaces, eager creation, tail and numeric positions

**What to build:** Workspace names become stable optional labels on dynamic workspaces. Declared names exist eagerly, each output has one tail, empty unnamed workspaces prune, numeric references clamp to the tail, and reload can unname removed declarations.

**Blocked by:** 07 — Key focus and workspace memory by identity

**Status:** resolved

- [x] `[[workspace]]` is `name` plus optional preferred output; `slot` is gone; names are globally unique with no aliases or runtime rename.
- [x] Declared names are created eagerly in declaration order before the tail; preferred output when attached, otherwise primary, with a no-output pool when no output exists.
- [x] Each output has exactly one unnamed empty tail; using or naming the tail grows a new one; focusing it alone does not.
- [x] Empty and unfocused unnamed workspaces prune; focused empties remain until focus leaves; named empties persist; the last-two-empty invariant holds.
- [x] Numeric references are 1-based, reject zero, have no ten cap, and clamp to the tail; focus, moves and window rules share that resolution.
- [x] Reload preserves existing names/identity/position/home; removed declarations unname and prune when eligible; re-declaring creates a new named workspace; a stale reference fails reload validation.
- [x] A user can reach and use a new workspace through numeric/above/below navigation without creating intermediate empty workspaces.
