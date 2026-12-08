use super::text::place_text;
use ge_assets::frontend_font::Glyph;
use ge_core::hud::text_box::PixelRect;

fn glyph(code_unit: u16, width: u16) -> Glyph {
    Glyph {
        code_unit,
        uv_min: [0., 0.],
        uv_max: [1., 1.],
        width,
        height: 10,
        spacing_raw: [0, 0],
    }
}

fn font() -> Vec<Glyph> {
    vec![
        glyph(0x20, 4),
        glyph(u16::from(b'a'), 6),
        glyph(u16::from(b'b'), 8),
    ]
}

fn lookup<'a>(font: &'a [Glyph]) -> impl Fn(u16) -> Option<&'a Glyph> {
    move |unit| font.iter().find(|g| g.code_unit == unit)
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

const RECT: PixelRect = PixelRect {
    x: 10,
    y: 20,
    width: 30,
    height: 100,
};

#[test]
fn glyphs_advance_by_scaled_width_and_skip_spaces_and_unknown_units() {
    let font = font();
    let placed = place_text(&units("ab?a"), RECT, 0.5, lookup(&font));
    let xs: Vec<f32> = placed.iter().map(|p| p.rect[0]).collect();
    assert_eq!(xs, [10., 13., 17.]);
    assert!(placed.iter().all(|p| p.rect[1] == 20. && p.rect[3] == 5.));
}

#[test]
fn escaped_newlines_and_overflowing_words_start_new_lines() {
    let font = font();
    let placed = place_text(&units("ab\\nab"), RECT, 1., lookup(&font));
    let rows: Vec<(f32, f32)> = placed.iter().map(|p| (p.rect[0], p.rect[1])).collect();
    assert_eq!(rows, [(10., 20.), (16., 20.), (10., 30.), (16., 30.)]);

    // "ab " is 18 wide; the next "bb" (16) would cross x=40 and wraps.
    let placed = place_text(&units("ab bb"), RECT, 1., lookup(&font));
    let last = placed.last().unwrap();
    assert_eq!((last.rect[0], last.rect[1]), (18., 30.));
}
