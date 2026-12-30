use std::collections::HashMap;

use mirui::input::event::scroll::ScrollOffset;
use mirui::prelude::*;
use mirui::surface::RenderViewport;

struct AxisSnap {
    last_snapped: ScrollOffset,
    rem_x: Fixed,
    rem_y: Fixed,
    epoch: u64,
}

/// Tracks per-scroll-container sub-pixel remainders so snapping `ScrollOffset` to the
/// physical pixel grid preserves slow precision-trackpad gestures without losing deltas.
#[derive(Default)]
pub struct ScrollSnapState {
    entries: HashMap<Entity, AxisSnap>,
    epoch: u64,
}

/// Return the physical-pixel grid divisor `k` such that `1 / k` logical pixels is exact
/// in 16.16 `Fixed` arithmetic and `k` divides `scale`, ensuring `(delta * scale)` is an
/// exact integer physical pixel count for MirUI's scroll-blit fast path.
#[inline]
fn exact_grid_divisor(scale: Fixed) -> i32 {
    if scale == Fixed::from_int(2) {
        2
    } else if scale == Fixed::from_int(4) {
        4
    } else {
        1
    }
}

/// Snap a logical coordinate to the nearest exact physical-pixel grid line.
#[inline]
pub fn snap_to_physical_grid(value: Fixed, scale: Fixed) -> Fixed {
    let div = exact_grid_divisor(scale);
    if div == 1 {
        value.round()
    } else {
        let scaled = value * Fixed::from_int(div);
        scaled.round() / Fixed::from_int(div)
    }
}

/// Keeps active `ScrollOffset` values aligned to exact physical pixel boundaries so
/// macOS trackpad & momentum scrolling consistently hit MirUI's `PaintedScroll`
/// hardware/framebuffer self-blit fast path instead of repainting the entire viewport.
#[system(order = PreRender)]
pub fn snap_scroll_offsets_to_physical_grid(
    viewport: res!(optional RenderViewport),
    state: res!(mut ScrollSnapState),
    rows: query!(Entity, mut ScrollOffset),
) {
    let scale = viewport.map_or(Fixed::ONE, |vp| vp.0.scale());
    if scale <= Fixed::ZERO {
        return;
    }

    state.epoch = state.epoch.wrapping_add(1);
    let epoch = state.epoch;

    for (entity, mut scroll) in rows {
        let current = *scroll;
        let entry = state.entries.entry(entity).or_insert(AxisSnap {
            last_snapped: current,
            rem_x: Fixed::ZERO,
            rem_y: Fixed::ZERO,
            epoch,
        });
        entry.epoch = epoch;

        if current == entry.last_snapped {
            continue;
        }

        let raw_dx = current.x - entry.last_snapped.x;
        let raw_dy = current.y - entry.last_snapped.y;

        let target_x = if current.x == Fixed::ZERO {
            entry.rem_x = Fixed::ZERO;
            Fixed::ZERO
        } else {
            entry.last_snapped.x + entry.rem_x + raw_dx
        };
        let target_y = if current.y == Fixed::ZERO {
            entry.rem_y = Fixed::ZERO;
            Fixed::ZERO
        } else {
            entry.last_snapped.y + entry.rem_y + raw_dy
        };

        let snapped_x = snap_to_physical_grid(target_x, scale);
        let snapped_y = snap_to_physical_grid(target_y, scale);

        entry.rem_x = target_x - snapped_x;
        entry.rem_y = target_y - snapped_y;
        entry.last_snapped = ScrollOffset {
            x: snapped_x,
            y: snapped_y,
        };

        if scroll.x != snapped_x || scroll.y != snapped_y {
            scroll.x = snapped_x;
            scroll.y = snapped_y;
        }
    }

    if state.entries.len() > 32 {
        state.entries.retain(|_, entry| entry.epoch == epoch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retina_2x_snaps_to_half_logical_pixels_with_exact_physical_deltas() {
        let scale = Fixed::from_int(2);
        let a = snap_to_physical_grid(Fixed::from_f32(11.33), scale);
        let b = snap_to_physical_grid(Fixed::from_f32(22.66), scale);
        assert_eq!(a, Fixed::from_f32(11.5));
        assert_eq!(b, Fixed::from_f32(22.5));
        let phys = (b - a) * scale;
        assert_eq!(phys, Fixed::from_int(phys.trunc_to_int()));
    }
}
