//! A soft shadow layer for an icon bitmap, drawn under the icon so a white or light grey icon still shows on light glass. Pure: a
//! bitmap in, a bitmap out.
//!
//! The layer is as big as the icon and black. Its alpha is the icon's alpha grown by a pixel, moved down a little and blurred: a
//! contour, so the thin strokes of a white line icon get an edge all round, not only the sliver a plain drop shadow leaves below
//! them. How dark it is follows how light the icon is: a coloured icon keeps a faint shadow, a white one gets a clear edge. The
//! pictures are straight alpha (as `resample` makes them), and black is the same straight or premultiplied, so the layer fits either.

use crate::thumbs::Bgra;

/// The shadow's darkest alpha, as a share of full, under a coloured or dark icon.
pub const SOFT: f32 = 0.25;
/// The same under a white or light grey icon.
pub const STRONG: f32 = 0.65;

/// How far the shadow is blurred, in px, for an icon `h` px tall: a 16 px tray icon 1, a 48 to 64 px dock icon 2.
fn reach(h: u32) -> usize {
    (((h + 16) / 32) as usize).max(1)
}

/// How far the shadow falls below the icon: half the blur, at least a pixel.
fn drop_px(h: u32) -> usize {
    reach(h).div_ceil(2)
}

/// How light the icon's visible pixels are, 0 (dark or saturated enough to show on white) to 1 (white or light grey).
fn lightness(src: &Bgra) -> f32 {
    let (mut sum, mut weight) = (0f32, 0f32);
    for p in src.data.chunks_exact(4) {
        let a = p[3] as f32 / 255.0;
        sum += a * (0.0722 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.2126 * p[2] as f32) / 255.0;
        weight += a;
    }
    if weight <= 0.0 {
        return 0.0;
    }
    let t = ((sum / weight - 0.55) / (0.9 - 0.55)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A box blur of radius `r` along one line (outside the line is transparent).
fn blur_line(src: &[f32], dst: &mut [f32], r: usize) {
    let n = src.len();
    let k = (2 * r + 1) as f32;
    for (i, d) in dst.iter_mut().enumerate() {
        *d = src[i.saturating_sub(r)..(i + r + 1).min(n)].iter().sum::<f32>() / k;
    }
}

/// The shadow of `src`: the same size, black, with the icon's alpha grown by a pixel, moved down and blurred (two box passes along
/// each axis), as dark as the icon is light (`SOFT` to `STRONG`).
pub fn shadow(src: &Bgra) -> Bgra {
    let (w, h) = (src.width as usize, src.height as usize);
    let mut out = Bgra { width: src.width, height: src.height, data: vec![0; w * h * 4] };
    if w == 0 || h == 0 || src.data.len() < w * h * 4 {
        return out;
    }
    let (r, dy) = (reach(src.height), drop_px(src.height));
    let alpha = |x: usize, y: usize| src.data[(y * w + x) * 4 + 3];
    let mut a = vec![0f32; w * h];
    for y in dy..h {
        let sy = y - dy;
        for x in 0..w {
            let mut m = 0u8;
            for yy in sy.saturating_sub(1)..(sy + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    m = m.max(alpha(xx, yy));
                }
            }
            a[y * w + x] = m as f32;
        }
    }
    let mut tmp = vec![0f32; w.max(h)];
    let mut line = vec![0f32; w.max(h)];
    for _ in 0..2 {
        for row in a.chunks_exact_mut(w) {
            blur_line(row, &mut tmp[..w], r);
            row.copy_from_slice(&tmp[..w]);
        }
        for x in 0..w {
            for y in 0..h {
                line[y] = a[y * w + x];
            }
            blur_line(&line[..h], &mut tmp[..h], r);
            for y in 0..h {
                a[y * w + x] = tmp[y];
            }
        }
    }
    let strength = SOFT + (STRONG - SOFT) * lightness(src);
    for (px, v) in out.data.chunks_exact_mut(4).zip(&a) {
        px[3] = (v * strength).round() as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square_of(size: u32, from: u32, to: u32, bgra: [u8; 4]) -> Bgra {
        let mut b = Bgra { width: size, height: size, data: vec![0; (size * size * 4) as usize] };
        for y in from..to {
            for x in from..to {
                let i = ((y * size + x) * 4) as usize;
                b.data[i..i + 4].copy_from_slice(&bgra);
            }
        }
        b
    }

    fn square(size: u32, from: u32, to: u32, alpha: u8) -> Bgra {
        square_of(size, from, to, [255, 255, 255, alpha])
    }

    fn alpha(b: &Bgra, x: u32, y: u32) -> u8 {
        b.data[((y * b.width + x) * 4 + 3) as usize]
    }

    fn darkest(b: &Bgra) -> u8 {
        b.data.chunks_exact(4).map(|p| p[3]).max().unwrap()
    }

    #[test]
    fn nothing_in_nothing_out() {
        for size in [16, 48, 64] {
            let s = shadow(&square(size, 0, 0, 0));
            assert_eq!((s.width, s.height), (size, size));
            assert!(s.data.iter().all(|&b| b == 0));
        }
    }

    #[test]
    fn the_shadow_reaches_further_below_the_icon_than_above_it() {
        for size in [16u32, 64] {
            let (from, to) = (size * 3 / 8, size * 5 / 8);
            let s = shadow(&square(size, from, to, 255));
            let mid = size / 2;
            assert!(alpha(&s, mid, to) > 0, "just below the bottom edge ({size} px)");
            assert!(alpha(&s, mid, to + 1) > 0);
            // grown by a pixel and blurred by twice the reach, moved down by the drop: the rows above that are clear
            let clear = from.saturating_sub(1 + 2 * reach(size) as u32 - drop_px(size) as u32);
            for y in 0..clear {
                assert!((0..size).all(|x| alpha(&s, x, y) == 0), "row {y} of {size}");
            }
            let (above, below) = (alpha(&s, mid, from - 1), alpha(&s, mid, to));
            assert!(below > above, "denser just below the icon ({below}) than just above it ({above})");
        }
    }

    #[test]
    fn a_thin_line_gets_an_edge_on_both_sides() {
        // a one pixel wide vertical white line, like the strokes of a line icon
        let mut b = Bgra { width: 48, height: 48, data: vec![0; 48 * 48 * 4] };
        for y in 8..40 {
            let i = (y * 48 + 24) * 4;
            b.data[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
        }
        let s = shadow(&b);
        assert!(alpha(&s, 22, 24) > 0 && alpha(&s, 26, 24) > 0, "left and right of the line");
    }

    #[test]
    fn the_shadow_is_black_and_as_dark_as_the_icon_is_light() {
        let white = shadow(&square(64, 8, 56, 255));
        assert!(white.data.chunks_exact(4).all(|p| p[..3] == [0, 0, 0]));
        let top = darkest(&white);
        assert!(top as f32 <= STRONG * 255.0 + 1.0 && top as f32 >= STRONG * 255.0 * 0.9, "{top}");
        // a saturated blue icon shows on white glass by itself: only the faint shadow
        let blue = darkest(&shadow(&square_of(64, 8, 56, [255, 80, 0, 255])));
        assert!(blue as f32 <= SOFT * 255.0 + 1.0, "{blue}");
        // a half see-through icon casts half the shadow
        let half = darkest(&shadow(&square(64, 8, 56, 128)));
        assert!(half < top);
    }

    #[test]
    fn reach_and_drop_grow_with_the_icon() {
        assert_eq!([reach(16), reach(24), reach(32), reach(48), reach(64), reach(137)], [1, 1, 1, 2, 2, 4]);
        assert_eq!([drop_px(16), drop_px(48), drop_px(137)], [1, 1, 2]);
    }

    #[test]
    fn a_bitmap_shorter_than_it_says_gives_an_empty_shadow() {
        let s = shadow(&Bgra { width: 8, height: 8, data: vec![255; 10] });
        assert!(s.data.iter().all(|&b| b == 0));
    }
}
