# 03: Clip client content to its slot

**What to build:** A client that ignores its proposed size is clipped at its slot's right and bottom content edges instead of overlapping neighbours. Output-edge clipping and the existing show/hide rule remain unchanged.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] Normal placement sends a content clip box with origin zero and content dimensions reduced by twice the border, floored at zero.
- [x] Interactive pointer and touch layout send the same content clip for the current geometry.
- [x] Output-edge clipping continues to use the existing clip box; content clipping never takes over the output-edge role.
- [x] Fullscreen windows skip content clipping; captured windows still clip to the current slot even though their proposed dimensions are frozen.
- [x] A both-edges-cut test pins the correct output intersection on each axis; the old "no content clip" test is rewritten to assert the new request rather than deleted.
