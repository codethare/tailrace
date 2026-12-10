# 01: Refresh the protocol pin and derive bind versions

**What to build:** Move the vendored river protocol basis to the workspace-capable pin, add the new workspace XML, raise the window-management interface to v7, and derive every bind version from the generated interface definitions. This is an expand/prefactor: it must not change runtime behaviour, and nothing consumes the workspace protocol yet.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] The protocol provenance records the new pin and the workspace XML, and the update path/README are consistent with it.
- [x] The window-management XML is v7; the workspace XML is present and byte-identical to the chosen pin.
- [x] All protocol binds use generated interface versions; no hand-written version literals remain.
- [x] The fake compositor still advertises the old interface set, and all existing tests stay green.
- [x] A protocol bump that is not implemented is still caught by code review or an explicit test, rather than silently accepted.
