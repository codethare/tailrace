// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: 0BSD

//! Scrolling column layout, ported from rill-ed layout/scroller.zig.
//!
//! Operates on the pure geometry view (`WindowGeom`) of a workspace's
//! windows; the caller maps to/from the real windows and snaps `current`
//! to `finish`.

use crate::layout::common;
use crate::types::{CenterFocused, Config, Rectangle, WindowGeom};

/// The workspace's stored centering decisions, kept by `layout::update` and
/// forgotten when the focus moves.
#[derive(Debug, Clone, Copy, Default)]
pub struct CenterState {
    /// `center_focused_window = "on_overflow"` latched a center for this focus.
    pub on_overflow: bool,
    /// `center_column` asked for the focused window to be centered.
    pub latch: bool,
}

/// Inputs for one scroller layout pass.
pub struct ApplyArgs<'a> {
    pub windows: &'a mut [WindowGeom],
    pub focused_window_idx: Option<usize>,
    pub anchor: Option<i32>,
    pub center: CenterState,
    pub output_rect: Rectangle,
    pub non_exclusive: Rectangle,
    pub config: &'a Config,
    pub y_offset: i32,
}

pub fn apply(args: ApplyArgs<'_>) {
    let ApplyArgs {
        windows,
        focused_window_idx,
        anchor,
        center,
        output_rect,
        non_exclusive,
        config,
        y_offset,
    } = args;

    for window in windows.iter_mut() {
        if window.is_floating {
            // A floating window that goes fullscreen still fills the output.
            // rill-ed leaves it at its rest rect here, which only looks right
            // for the focused window (the compositor owns that one).
            let mut finish = if window.is_fullscreen {
                output_rect
            } else {
                window.floating
            };
            finish.y += y_offset;
            window.finish = Some(finish);
        }
    }

    if focused_window_idx.is_some_and(|idx| idx >= windows.len()) {
        return;
    }
    // Nothing tiled to focus: the focused window is floating, or the workspace
    // has no focus at all (a sticky window pulled onto an empty one). Either
    // way the strip is anchored on the first tiled window instead of following
    // the focus, so every window still gets a layout.
    let focused_window_idx = focused_window_idx.filter(|idx| !windows[*idx].is_floating);
    let window_count = windows.len();

    // Floating windows take no space in the strip; only tiled windows count
    // for the single-window fill and .single centering below.
    let tiled_count = windows.iter().filter(|w| !w.is_floating).count();

    let should_center = center.latch
        || config.always_center_single_column && tiled_count == 1
        || match config.center_focused_window {
            CenterFocused::Never => false,
            CenterFocused::Always => true,
            CenterFocused::Single => tiled_count == 1,
            CenterFocused::OnOverflow => center.on_overflow,
        };

    let mut rectangle;

    if let Some(focused_window_idx) = focused_window_idx {
        rectangle = focused_window_layout(
            &windows[focused_window_idx],
            output_rect,
            non_exclusive,
            config,
            y_offset,
            should_center,
            anchor,
        );
        windows[focused_window_idx].finish = Some(rectangle);

        // Unfocused windows to the right of focused
        rectangle.x += rectangle.width + config.horizontal_gap;
        for window in windows[focused_window_idx + 1..].iter_mut() {
            if window.is_floating {
                continue;
            }
            unfocused_window_layout(
                window,
                &mut rectangle,
                output_rect,
                non_exclusive,
                config,
                y_offset,
            );
            window.finish = Some(rectangle);
            rectangle.x += rectangle.width + config.horizontal_gap;
        }

        // Unfocused windows to the left of focused
        rectangle.x = windows[focused_window_idx].finish.unwrap().x;
        let mut window_idx = focused_window_idx;
        while window_idx > 0 {
            window_idx -= 1;
            let window = &mut windows[window_idx];
            if window.is_floating {
                continue;
            }
            unfocused_window_layout(
                window,
                &mut rectangle,
                output_rect,
                non_exclusive,
                config,
                y_offset,
            );
            rectangle.x -= config.horizontal_gap + rectangle.width;
            window.finish = Some(rectangle);
        }
    } else {
        // No focused tile: lay out every tiled window from the first one.
        // Keep anchor at its current.x (no left-edge clamp) so the strip
        // preserves its scroll position instead of jumping back to the
        // leftmost window.
        let Some(anchor_idx) = windows.iter().position(|w| !w.is_floating) else {
            return;
        };

        let width_with_gap = width_with_gap(&windows[anchor_idx], non_exclusive, config);

        rectangle = Rectangle {
            width: width_with_gap - config.horizontal_gap,
            height: non_exclusive.height - 2 * config.vertical_gap,
            x: windows[anchor_idx].current.x,
            y: non_exclusive.y + config.vertical_gap + y_offset,
        };

        if should_center {
            rectangle.x = non_exclusive.x + non_exclusive.width / 2 - rectangle.width / 2;
        }

        if windows[anchor_idx].is_fullscreen {
            rectangle = output_rect;
            rectangle.y += y_offset;
        }
        windows[anchor_idx].finish = Some(rectangle);

        let mut i = (anchor_idx + 1) % window_count;
        while i != anchor_idx {
            let window = &mut windows[i];
            if !window.is_floating {
                rectangle.x += rectangle.width + config.horizontal_gap;
                unfocused_window_layout(
                    window,
                    &mut rectangle,
                    output_rect,
                    non_exclusive,
                    config,
                    y_offset,
                );
                window.finish = Some(rectangle);
            }
            i = (i + 1) % window_count;
        }
    }

    if !should_center {
        snap_to_edge(windows, non_exclusive, config.horizontal_gap);
    }

    // Maximize-to-edges covers the workspace area, gaps included, without
    // taking a wider slot: the neighbours keep their positions underneath.
    for window in windows.iter_mut() {
        if window.is_maximized_to_edges && !window.is_floating && !window.is_fullscreen {
            let mut finish = non_exclusive;
            finish.y += y_offset;
            window.finish = Some(finish);
        }
    }

    for window in windows.iter_mut() {
        common::skip_if_at_rest(window);
    }
}

/// niri's `on-overflow` test: do the focused window and the window the focus
/// came from *not* fit on the output together? niri takes the neighbour of the
/// focused window toward the previous one, so the two can be several columns
/// apart. Floating windows take no space in the strip and are skipped the same
/// way the layout skips them.
pub fn overflows(
    windows: &[WindowGeom],
    focused_idx: Option<usize>,
    previous_idx: Option<usize>,
    non_exclusive: Rectangle,
    config: &Config,
) -> bool {
    // First pass for this workspace, or the focus never moved: niri fits.
    let (Some(focused_idx), Some(previous_idx)) = (focused_idx, previous_idx) else {
        return false;
    };
    if previous_idx == focused_idx || focused_idx >= windows.len() {
        return false;
    }

    let step: isize = if previous_idx > focused_idx { 1 } else { -1 };
    let mut idx = focused_idx as isize + step;
    let neighbour = loop {
        if idx < 0 || idx as usize >= windows.len() {
            return false;
        }
        let window = &windows[idx as usize];
        if !window.is_floating {
            break window;
        }
        idx += step;
    };

    // Each width is computed with a gap folded in, so the pair plus the gaps
    // around and between them come to a single `horizontal_gap`.
    let neighbour_width = width_with_gap(neighbour, non_exclusive, config);
    let focused_width = width_with_gap(&windows[focused_idx], non_exclusive, config);
    neighbour_width + focused_width + config.horizontal_gap > non_exclusive.width
}

/// Width of a window's slot with the gap folded into it (the caller subtracts
/// the gap), clamped to the window's content bounds: a client that cannot
/// shrink below its own minimum must not be squeezed into a narrower slot.
fn width_with_gap(window: &WindowGeom, non_exclusive: Rectangle, config: &Config) -> i32 {
    let gap = config.horizontal_gap;
    let borders = 2 * config.border.width as i32;
    let base_width = (non_exclusive.width - gap) as f32;
    // Safety net for state written without going through config validation
    // (or a future action that forgets to clamp): a tiled column never
    // occupies more than the full strip width.
    let proportion = if window.proportion.is_finite() {
        window.proportion.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let width_with_gap = (base_width * proportion) as i32;

    let content = (width_with_gap - gap - borders).max(0);
    let clamped = if content < window.bounds.min_width {
        window.bounds.min_width
    } else if window.bounds.max_width > 0 && content > window.bounds.max_width {
        window.bounds.max_width
    } else {
        content
    };
    // A column is never narrower than the border ring (twice the border
    // width): a zero-content window would otherwise be invisible, and a
    // negative client hint must not defeat the floor.
    let content = clamped.max(0);
    content + gap + borders
}

fn focused_window_layout(
    window: &WindowGeom,
    output_rect: Rectangle,
    non_exclusive: Rectangle,
    config: &Config,
    y_offset: i32,
    should_center: bool,
    anchor: Option<i32>,
) -> Rectangle {
    let width_with_gap = width_with_gap(window, non_exclusive, config);

    let mut rectangle = Rectangle {
        width: width_with_gap - config.horizontal_gap,
        height: non_exclusive.height - 2 * config.vertical_gap,
        x: anchor.unwrap_or(window.current.x),
        y: non_exclusive.y + config.vertical_gap + y_offset,
    };

    if should_center {
        rectangle.x = non_exclusive.x + non_exclusive.width / 2 - rectangle.width / 2;
    } else if rectangle.x < non_exclusive.x + config.horizontal_gap {
        rectangle.x = non_exclusive.x + config.horizontal_gap;
    } else if rectangle.x + width_with_gap > non_exclusive.x + non_exclusive.width {
        rectangle.x = (non_exclusive.x + non_exclusive.width - width_with_gap)
            .max(non_exclusive.x + config.horizontal_gap);
    }

    if window.is_fullscreen {
        rectangle = output_rect;
        rectangle.y += y_offset;
    }
    rectangle
}

fn unfocused_window_layout(
    window: &WindowGeom,
    rectangle: &mut Rectangle,
    output_rect: Rectangle,
    non_exclusive: Rectangle,
    config: &Config,
    y_offset: i32,
) {
    if window.is_fullscreen {
        rectangle.width = output_rect.width;
        rectangle.height = output_rect.height;
        rectangle.y = output_rect.y + y_offset;
    } else {
        let width_with_gap = width_with_gap(window, non_exclusive, config);

        rectangle.width = width_with_gap - config.horizontal_gap;
        rectangle.height = non_exclusive.height - 2 * config.vertical_gap;
        rectangle.y = non_exclusive.y + config.vertical_gap + y_offset;
    }
}

fn snap_to_edge(windows: &mut [WindowGeom], non_exclusive: Rectangle, gap: i32) {
    if windows.is_empty() {
        return;
    }

    let Some(head_idx) = windows.iter().position(|w| !w.is_floating) else {
        return;
    };
    let Some(head_finish) = windows[head_idx].finish else {
        return;
    };

    let Some(tail_idx) = windows.iter().rposition(|w| !w.is_floating) else {
        return;
    };
    let Some(tail_finish) = windows[tail_idx].finish else {
        return;
    };

    let left = non_exclusive.x + gap;
    let head_distance = (head_finish.x > left).then(|| head_finish.x - left);

    let right = non_exclusive.x + non_exclusive.width - gap;
    let tail_end = tail_finish.x + tail_finish.width;
    let tail_distance = (tail_end < right).then(|| (right - tail_end).min(left - head_finish.x));

    for window in windows.iter_mut() {
        if window.is_floating {
            continue;
        }
        if let Some(finish) = &mut window.finish {
            if let Some(distance) = head_distance {
                finish.x -= distance;
            } else if let Some(distance) = tail_distance {
                finish.x += distance;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::WindowGeom;

    const OUTPUT: Rectangle = Rectangle {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    const NON_EXCLUSIVE: Rectangle = Rectangle {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };

    fn apply(windows: &mut [WindowGeom], focused: Option<usize>, config: &Config) {
        super::apply(ApplyArgs {
            windows,
            focused_window_idx: focused,
            anchor: None,
            center: CenterState::default(),
            output_rect: OUTPUT,
            non_exclusive: NON_EXCLUSIVE,
            config,
            y_offset: 0,
        });
    }

    /// Mirrors the coordinator's snap: settle windows at their finish.
    fn settle(windows: &mut [WindowGeom]) {
        for w in windows.iter_mut() {
            if let Some(finish) = w.finish {
                w.current = finish;
                w.sent_current = Some(finish);
                w.finish = None;
            }
        }
    }

    fn tiled(proportion: f32) -> WindowGeom {
        WindowGeom::new(proportion, Rectangle::default())
    }

    #[test]
    fn floating_window_frees_slot_last_tiled_keeps_proportion() {
        let config = Config::default();
        let mut windows = vec![tiled(0.5), tiled(0.5)];
        let focused = Some(1);

        apply(&mut windows, focused, &config);
        settle(&mut windows);

        // Toggle the focused window floating (mirrors the keybinding handler:
        // current is NOT snapped to floating).
        windows[1].is_floating = true;
        windows[1].floating = Rectangle {
            x: 460,
            y: 190,
            width: 1000,
            height: 700,
        };

        apply(&mut windows, focused, &config);

        // The remaining tiled window keeps its stored proportion; new windows
        // do not change an existing column's width.
        let a = &windows[0];
        let base_width = (NON_EXCLUSIVE.width - config.horizontal_gap) as f32;
        let expected_width_with_gap = (base_width * a.proportion) as i32;
        let a_rect = a.finish.unwrap_or(a.current);
        assert_eq!(
            a_rect.width,
            expected_width_with_gap - config.horizontal_gap
        );
        // The floating window keeps its floating rectangle.
        assert!(windows[1].finish.unwrap().eql(windows[1].floating));
        // Stored proportions are untouched so un-floating restores the split.
        assert_eq!(windows[0].proportion, 0.5);
    }

    #[test]
    fn spawn_floating_while_focus_scrolled_right_preserves_strip_position() {
        let config = Config::default();
        let mut windows = vec![tiled(0.34), tiled(0.34), tiled(0.34)];

        apply(&mut windows, Some(2), &config);
        settle(&mut windows);

        let before: Vec<i32> = windows.iter().map(|w| w.current.x).collect();

        windows.push(WindowGeom {
            proportion: 0.5,
            is_floating: true,
            floating: Rectangle {
                x: 460,
                y: 190,
                width: 1000,
                height: 700,
            },
            current: Rectangle {
                x: 460,
                y: 190,
                width: 1000,
                height: 700,
            },
            ..WindowGeom::new(0.5, Rectangle::default())
        });

        apply(&mut windows, Some(3), &config);

        for (i, w) in windows.iter().take(3).enumerate() {
            assert_eq!(w.finish.unwrap_or(w.current).x, before[i], "window {i}");
        }
    }

    /// A proportion above 1.0 (a bad rule or a programmatic write that bypassed
    /// validation) must not make the slot wider than the output. The consumer
    /// clamps as a safety net.
    #[test]
    fn a_proportion_above_one_is_clamped_to_the_output_width() {
        let config = Config::default();
        let mut windows = vec![tiled(2.0)];

        apply(&mut windows, Some(0), &config);

        let finish = windows[0].finish.expect("finish computed");
        assert_eq!(
            finish.width,
            NON_EXCLUSIVE.width - 2 * config.horizontal_gap,
            "the slot must leave one gap on each side"
        );
        assert!(finish.x >= NON_EXCLUSIVE.x + config.horizontal_gap);
        assert!(
            finish.x + finish.width + config.horizontal_gap
                <= NON_EXCLUSIVE.x + NON_EXCLUSIVE.width
        );
    }

    #[test]
    fn new_tiled_window_snaps_in_from_offscreen_right_edge() {
        let config = Config::default();

        // Mirrors window.add(): current starts just past the right edge.
        let mut start = common::initial_rectangle(NON_EXCLUSIVE, &config);
        start.x = NON_EXCLUSIVE.x + NON_EXCLUSIVE.width;

        let mut windows = vec![tiled(0.5)];
        windows[0].current = start;
        windows[0].floating = start;

        apply(&mut windows, Some(0), &config);

        let w = &windows[0];
        let finish = w.finish.expect("finish computed");
        // Finish is the on-screen rightmost slot, not the off-screen start.
        assert!(finish.x < NON_EXCLUSIVE.x + NON_EXCLUSIVE.width);
        assert!(finish.x >= NON_EXCLUSIVE.x);
    }

    /// A workspace with windows but no focus still gets a layout. Sticky
    /// windows are pulled onto the focused workspace even when it has no
    /// focused window, and that must not freeze their geometry: left over from
    /// a larger output, the window still follows a smaller one.
    #[test]
    fn windows_without_focus_are_still_laid_out() {
        let config = Config::default();
        let stale = Rectangle {
            x: 9,
            y: 9,
            width: 946,
            height: 1062,
        };
        let mut windows = vec![tiled(0.5)];
        windows[0].current = stale;
        windows[0].floating = stale;

        let small = Rectangle {
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        };
        super::apply(ApplyArgs {
            windows: &mut windows,
            focused_window_idx: None,
            anchor: None,
            center: CenterState::default(),
            output_rect: small,
            non_exclusive: small,
            config: &config,
            y_offset: 0,
        });

        let finish = windows[0]
            .finish
            .expect("an unfocused workspace is still laid out");
        assert_eq!(finish.height, small.height - 2 * config.vertical_gap);
    }

    /// niri's `on-overflow`: center only when the newly focused window does
    /// not fit next to the one the focus came from. Two 0.5 windows exactly
    /// fill a 1920px output (three 9px gaps), so that pair must not overflow;
    /// 0.6 + 0.5 must. The comparison is taken toward the previous window, and
    /// floats do not take up space in the strip.
    #[test]
    fn overflows_only_when_the_pair_does_not_fit() {
        let config = Config::default();
        let pair = |a: f32, b: f32| vec![tiled(a), tiled(b)];

        // 0.5 + 0.5 fits exactly: 955 + 955 + 9 == 1919 <= 1920.
        let windows = pair(0.5, 0.5);
        assert!(!overflows(
            &windows,
            Some(1),
            Some(0),
            NON_EXCLUSIVE,
            &config
        ));
        assert!(!overflows(
            &windows,
            Some(0),
            Some(1),
            NON_EXCLUSIVE,
            &config
        ));

        let windows = pair(0.6, 0.5);
        assert!(overflows(
            &windows,
            Some(1),
            Some(0),
            NON_EXCLUSIVE,
            &config
        ));
        assert!(overflows(
            &windows,
            Some(0),
            Some(1),
            NON_EXCLUSIVE,
            &config
        ));

        // No previous focus, or none at all, never centers.
        let windows = pair(1.0, 1.0);
        assert!(!overflows(&windows, Some(1), None, NON_EXCLUSIVE, &config));
        assert!(!overflows(&windows, None, None, NON_EXCLUSIVE, &config));
        assert!(!overflows(
            &windows,
            Some(0),
            Some(0),
            NON_EXCLUSIVE,
            &config
        ));

        // The neighbour toward the previous window is the one that counts:
        // 0.4 + 0.5 fits, 0.6 + 0.5 does not.
        let windows = vec![tiled(0.4), tiled(0.5), tiled(0.6)];
        assert!(!overflows(
            &windows,
            Some(1),
            Some(0),
            NON_EXCLUSIVE,
            &config
        ));
        assert!(overflows(
            &windows,
            Some(1),
            Some(2),
            NON_EXCLUSIVE,
            &config
        ));

        // A float in between is skipped: 0.5 + 0.5 either side of it.
        let mut windows = vec![tiled(0.5), tiled(0.5), tiled(0.5)];
        windows[1].is_floating = true;
        assert!(!overflows(
            &windows,
            Some(2),
            Some(0),
            NON_EXCLUSIVE,
            &config
        ));

        // An ordinary floating window can still be the focused side of the
        // pair; scratchpad Show suppresses this check at the layout layer,
        // not inside the pure width test.
        let mut windows = vec![tiled(0.6), tiled(0.5)];
        windows[1].is_floating = true;
        assert!(overflows(
            &windows,
            Some(1),
            Some(0),
            NON_EXCLUSIVE,
            &config
        ));
    }

    #[test]
    fn center_single_centers_lone_window() {
        let config = Config {
            center_focused_window: CenterFocused::Single,
            ..Config::default()
        };
        let mut windows = vec![tiled(0.5)];
        apply(&mut windows, Some(0), &config);
        let finish = windows[0].finish.unwrap();
        assert_eq!(finish.x, (1920 - finish.width) / 2);

        // With a second tiled window, no centering.
        windows.push(tiled(0.5));
        apply(&mut windows, Some(0), &config);
        assert_ne!(
            windows[0].finish.unwrap().x,
            (1920 - windows[0].finish.unwrap().width) / 2
        );
    }

    /// A client whose minimum width is wider than its slot gets a wider slot
    /// instead of a proposal it will refuse: the neighbours move over.
    #[test]
    fn a_minimum_width_widens_the_slot() {
        let config = Config::default();
        let mut windows = vec![tiled(0.25), tiled(0.5)];
        windows[0].bounds.min_width = 800;

        apply(&mut windows, Some(0), &config);

        let wide = windows[0].finish.unwrap();
        // Content 800 plus the 3px borders on both sides.
        assert_eq!(wide.width, 806);
        // The next window starts after the widened slot, not over it.
        assert_eq!(
            windows[1].finish.unwrap().x,
            wide.x + wide.width + config.horizontal_gap
        );
    }

    /// The same slot, but bounded from above by a window rule.
    #[test]
    fn a_maximum_width_narrows_the_slot() {
        let config = Config::default();
        let mut windows = vec![tiled(0.5)];
        windows[0].bounds.max_width = 400;

        apply(&mut windows, Some(0), &config);
        assert_eq!(windows[0].finish.unwrap().width, 406);
    }

    /// A client's negative minimum must not defeat the slot floor: a column is
    /// never narrower than the border ring (twice the border width), so a
    /// zero-content window cannot disappear.
    #[test]
    fn a_negative_client_minimum_cannot_shrink_the_slot_below_the_borders() {
        let config = Config::default();
        let border_ring = 2 * config.border.width as i32;
        for min_width in [-1, -500] {
            let mut windows = vec![tiled(0.001)];
            windows[0].bounds.min_width = min_width;

            apply(&mut windows, Some(0), &config);

            assert_eq!(
                windows[0].finish.unwrap().width,
                border_ring,
                "min_width = {min_width} must not shrink the slot below the borders"
            );
        }
    }

    /// Maximize-to-edges fills the workspace area over the gaps without taking
    /// a wider slot, so the neighbours stay where they were.
    #[test]
    fn maximize_to_edges_covers_the_workspace_without_moving_neighbours() {
        let config = Config::default();
        let mut windows = vec![tiled(0.5), tiled(0.5)];

        apply(&mut windows, Some(0), &config);
        let neighbour = windows[1].finish.unwrap();

        windows[0].is_maximized_to_edges = true;
        apply(&mut windows, Some(0), &config);

        assert_eq!(windows[0].finish.unwrap(), NON_EXCLUSIVE);
        assert_eq!(windows[1].finish.unwrap(), neighbour);
    }

    /// `center_column` centers the focused window whatever
    /// `center_focused_window` says, and `always_center_single_column` centers
    /// a lone window on a `never` workspace.
    #[test]
    fn centering_latch_and_single_column_override_the_config() {
        let config = Config::default();
        let mut windows = vec![tiled(0.5), tiled(0.5)];

        super::apply(ApplyArgs {
            windows: &mut windows,
            focused_window_idx: Some(0),
            anchor: None,
            center: CenterState {
                on_overflow: false,
                latch: true,
            },
            output_rect: OUTPUT,
            non_exclusive: NON_EXCLUSIVE,
            config: &config,
            y_offset: 0,
        });
        let finish = windows[0].finish.unwrap();
        assert_eq!(finish.x, (1920 - finish.width) / 2);

        let lonely = Config {
            always_center_single_column: true,
            ..Config::default()
        };
        let mut one = vec![tiled(0.5)];
        apply(&mut one, Some(0), &lonely);
        let finish = one[0].finish.unwrap();
        assert_eq!(finish.x, (1920 - finish.width) / 2);
    }
}
