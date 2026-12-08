use crate::hud::text_box::{NormalizedRect, PixelRect, Viewport, text_box_rect};

const VIEW: Viewport = Viewport {
    width: 640,
    height: 480,
};

#[test]
fn products_truncate_and_extent_is_the_truncated_difference() {
    let rect = NormalizedRect {
        x0: 0.2,
        y0: 0.4,
        x1: 0.8,
        y1: 0.7,
    };
    assert_eq!(
        text_box_rect(rect, VIEW, false),
        PixelRect {
            x: 128,
            y: 192,
            width: 384,
            height: 144,
        }
    );
}

#[test]
fn squeeze_scales_horizontal_edges_about_the_centre_only() {
    let rect = NormalizedRect {
        x0: 0.1,
        y0: 0.25,
        x1: 0.9,
        y1: 0.75,
    };
    let squeezed = text_box_rect(rect, VIEW, true);
    // f32: 0.5 + 0.75 * (0.1 - 0.5) lands just below 0.2, and truncation keeps 127.
    assert_eq!(squeezed.x, 127);
    assert_eq!(squeezed.width, 383);
    assert_eq!(squeezed.y, 120);
    assert_eq!(squeezed.height, 240);
}
