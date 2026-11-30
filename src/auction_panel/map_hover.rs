//! PropertyAuctionWindow's 0x415a80 -> 0x43dd90 hover-only activity consumer.
use super::MapBlock;
use crate::x87::Sum;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub bounds: [f32; 4],
    pub pointer: Option<[i32; 2]>,
    pub blocked: bool,
    pub modal: bool,
    pub restricted: Option<i32>,
}

impl Request {
    /// 0x4342c0 uses strict X edges, inclusive Y, and the right-button gate.
    pub fn inside(self) -> bool {
        self.pointer.is_some_and(|[x, y]| {
            !self.blocked
                && x as f32 > self.bounds[0]
                && (x as f32) < self.bounds[2]
                && y as f32 >= self.bounds[1]
                && y as f32 <= self.bounds[3]
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hover {
    pub category: Option<usize>,
    pub reset_cursor: bool,
}

/// One retained presentation subscription; closing the view drops its owner.
#[derive(Default)]
pub struct Activity {
    pub admitted: bool,
    pub request: Option<Request>,
    pub refresh: Option<(Request, Hover)>,
    pub hover: Hover,
}

impl Activity {
    pub fn sample<'a>(&mut self, blocks: impl IntoIterator<Item = &'a MapBlock>) {
        if self.admitted
            && let Some(request) = self.request
        {
            self.hover = track(request, self.hover, blocks);
            self.refresh = Some((request, self.hover));
        }
    }
}

/// The auction passes false for 0x43dd90's cursor-selection argument: no
/// hand cursor, click, camera focus or auction-lot selection is produced.
pub fn track<'a>(
    request: Request,
    previous: Hover,
    blocks: impl IntoIterator<Item = &'a MapBlock>,
) -> Hover {
    let inside = request.inside();
    // 0x43ddbd returns before clearing +1238/+123c under the modal.
    if request.modal && inside {
        return Hover {
            reset_cursor: true,
            ..previous
        };
    }
    let mut hover = Hover {
        category: None,
        reset_cursor: inside,
    };
    let Some(pointer) = request.pointer else {
        return hover;
    };
    let [l, t, r, b] = request.bounds;
    let origin = [
        ((f64::from(l) + f64::from(r)) * 0.5) as f32,
        ((f64::from(t) + f64::from(b)) * 0.5) as f32,
    ];
    for block in blocks {
        if block.flags & 1 != 0
            || request
                .restricted
                .is_some_and(|allowed| allowed != block.category as i32)
        {
            continue;
        }
        let Some([left, top, right, bottom]) = hit_bounds(origin, block) else {
            continue;
        };
        if pointer[0] >= left && pointer[0] <= right && pointer[1] >= top && pointer[1] <= bottom {
            hover.category = Some(block.category);
            break;
        }
    }
    hover
}

fn hit_bounds(origin: [f32; 2], block: &MapBlock) -> Option<[i32; 4]> {
    // 0x43de50..0x43ded8: hit scale .1 (draw scale .12), retained
    // horizontal precision, stored F32 height/top, then truncation to int.
    let mut width = Sum::from_f32(block.size[0]).ok()?;
    width.mul_f32(0.1).ok()?;
    let mut height = Sum::from_f32(block.size[1]).ok()?;
    height.mul_f32(0.1).ok()?;
    let height = height.to_f32();
    let coordinate = |center, scale, origin, extent: Sum| {
        let mut n = Sum::from_f32(center).ok()?;
        n.mul_f32(scale).ok()?;
        n.add_f32(origin).ok()?;
        let mut half = extent;
        half.mul_f32(-0.5).ok()?;
        n.add(half);
        Some(n)
    };
    let left = coordinate(block.center[0], 0.1, origin[0], width)?;
    let top = coordinate(
        block.center[1],
        -0.1,
        origin[1],
        Sum::from_f32(height).ok()?,
    )?
    .to_f32();
    let mut right = left;
    right.add(width);
    let mut bottom = Sum::from_f32(top).ok()?;
    bottom.add_f32(height).ok()?;
    Some([
        left.ftol_low_word(),
        Sum::from_f32(top).ok()?.ftol_low_word(),
        right.ftol_low_word(),
        bottom.ftol_low_word(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn block() -> MapBlock {
        MapBlock {
            category: 7,
            flags: 0,
            center: [0.; 2],
            size: [100.; 2],
            color: 0,
            owner: None,
        }
    }
    fn request() -> Request {
        Request {
            bounds: [0., 0., 100., 100.],
            pointer: Some([50, 50]),
            blocked: false,
            modal: false,
            restricted: None,
        }
    }
    #[test]
    fn auction_map_hover_refreshes_stationary_pointer_and_clears_misses() {
        let mut activity = Activity {
            admitted: true,
            request: Some(request()),
            ..Default::default()
        };
        let mut block = block();
        activity.sample([&block]);
        assert_eq!(
            activity.hover,
            Hover {
                category: Some(7),
                reset_cursor: true
            }
        );
        block.flags = 1;
        assert_eq!(activity.hover.category, Some(7));
        activity.admitted = false;
        activity.sample([&block]);
        assert_eq!(activity.hover.category, Some(7));
        activity.admitted = true;
        activity.sample([&block]);
        assert_eq!(
            activity.hover,
            Hover {
                category: None,
                reset_cursor: true
            }
        );
    }
    #[test]
    fn auction_map_hover_respects_modal_restriction_and_original_hit_extent() {
        let block = block();
        let previous = Hover {
            category: Some(3),
            reset_cursor: false,
        };
        let mut request = request();
        request.modal = true;
        assert_eq!(track(request, previous, [&block]).category, Some(3));
        request.modal = false;
        request.restricted = Some(-1);
        assert_eq!(track(request, previous, [&block]).category, None);
        request.restricted = Some(7);
        request.pointer = Some([55, 50]);
        assert_eq!(track(request, previous, [&block]).category, Some(7));
        request.pointer = Some([56, 50]); // still within the .12 drawn extent
        assert_eq!(track(request, previous, [&block]).category, None);
        request.pointer = Some([0, 50]);
        assert!(!request.inside());
        request.pointer = Some([50, 0]);
        assert!(request.inside());
        request.blocked = true;
        assert!(!request.inside());
    }
}
