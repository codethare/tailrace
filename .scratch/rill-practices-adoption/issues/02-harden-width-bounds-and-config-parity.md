# 02: Harden width bounds and configuration parity

**What to build:** Make invalid widths fail loudly and make every resize path agree on the minimum visible window size. Keep the example configuration exactly in sync with the built-in defaults, and protect the unequal-width window swap.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] A rule with negative `min_width` or `max_width` is rejected; zero still means no bound.
- [x] The slot-width calculation explicitly enforces a minimum of twice the border width, so a negative client hint cannot defeat it.
- [x] Pointer and touch resize stop at twice the border width, matching keyboard resize; a floating window cannot be dragged to zero size.
- [x] Parsing the example configuration produces exactly the default configuration; future non-default example values stay commented.
- [x] An unequal-width left and right swap regression pins right-edge alignment; the implementation changes only if the test exposes the formula.
