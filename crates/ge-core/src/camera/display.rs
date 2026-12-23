//! The game display and per-user render view rectangles the phase-21 view tail
//! reads. Values come from the boot code: the video mode table (0x80010a20),
//! the game display constructor and its boot rectangle (0x80009040,
//! 0x8000b6a0), the render view factory (0x80170120, 0x80170a30) and the
//! split-screen layout (0x80170c90). The screen origin words are the reset
//! values (0x802d4df0) and neither viewport has a parent.

/// Frame buffer size of the video mode copied into the graphics object.
pub const VIDEO_MODE: [u16; 2] = [640, 448];
/// Rectangle the boot state gives the game display object.
pub const GAME_BOOT_RECT: [i32; 4] = [0, 0, 1, 1];
/// Field of view word +0x32c both viewport constructors store, in degrees.
pub const VIEW_FOV_DEGREES: f32 = 64.0;
/// 0x806ed1a8, the field of view the view tail gives the game view, in radians.
pub const TAIL_GAME_VIEW_RADIANS: f32 = f32::from_bits(0x3f5f_66f3);
/// Loader scalars +0xc0/+0xc4 copied into view words +0x48/+0x4c.
pub const LOADER_VIEW_SCALARS: [f32; 2] = [f32::from_bits(0x3a83_126f), 1500.0];

/// One viewport's rectangle and derived centre (+0x64/+0x68).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// +0x34..+0x40: x, y, width, height after the parent or screen origin.
    pub rect: [i32; 4],
    pub center: [f32; 2],
}

impl Viewport {
    /// 0x80379540 then 0x80379770 for a viewport without a parent.
    pub fn root(rect: [i32; 4], screen_origin: [i32; 2]) -> Self {
        Self {
            rect: [
                rect[0].wrapping_add(screen_origin[0]),
                rect[1].wrapping_add(screen_origin[1]),
                rect[2],
                rect[3],
            ],
            center: [rect[2] as f32 * 0.5, rect[3] as f32 * 0.5],
        }
    }

    /// Layout 0 of 0x80170c90: one view over the whole frame buffer.
    pub fn single_view() -> Self {
        Self::root(
            [0, 0, i32::from(VIDEO_MODE[0]), i32::from(VIDEO_MODE[1])],
            [0, 0],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_viewports_take_the_origin_and_halve_their_extent() {
        let view = Viewport::root([2, 3, 100, 50], [1, -1]);
        assert_eq!(view.rect, [3, 2, 100, 50]);
        assert_eq!(view.center, [50.0, 25.0]);
        let single = Viewport::single_view();
        assert_eq!(single.rect, [0, 0, 640, 448]);
        assert_eq!(single.center, [320.0, 224.0]);
    }
}
