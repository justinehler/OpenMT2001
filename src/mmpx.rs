//! MMPX 2× pixel-art magnification (McGuire & Gagiu, JCGT 2021).
//! https://jcgt.org/published/0010/02/04/
//!
//! Rules adapted from the authors' MIT-licensed reference; see
//! THIRD_PARTY_NOTICES.md. Every output pixel is an unchanged input RGBA
//! colour: alpha participates in equality and is never interpolated.

type Pixel = [u8; 4];

fn luma([r, g, b, a]: Pixel) -> u32 {
    (u32::from(r) + u32::from(g) + u32::from(b) + 1) * (256 - u32::from(a))
}
fn all<const N: usize>(color: Pixel, pixels: [Pixel; N]) -> bool {
    pixels.into_iter().all(|pixel| pixel == color)
}
fn none<const N: usize>(color: Pixel, pixels: [Pixel; N]) -> bool {
    pixels.into_iter().all(|pixel| pixel != color)
}

/// Magnify tightly packed, row-major RGBA8 to `2 * width` by `2 * height`.
/// Samples outside the image clamp to its edge. Empty images return empty.
///
/// # Panics
/// Panics if the input length does not match the dimensions or the output
/// dimensions/byte count overflow the host address space.
pub fn scale2x(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let width = width as usize;
    let height = height as usize;
    let length = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(4))
        .expect("MMPX input dimensions overflow");
    assert_eq!(
        rgba.len(),
        length,
        "MMPX input must be tightly packed RGBA8"
    );
    let output_len = length
        .checked_mul(4)
        .expect("MMPX output dimensions overflow");
    let mut output = vec![0; output_len];
    if width == 0 || height == 0 {
        return output;
    }
    let output_width = width.checked_mul(2).expect("MMPX output width overflow");
    let (pixels, _) = rgba.as_chunks::<4>();
    for y in 0..height {
        for x in 0..width {
            let sample = |dx: isize, dy: isize| {
                pixels[y.saturating_add_signed(dy).min(height - 1) * width
                    + x.saturating_add_signed(dx).min(width - 1)]
            };
            // Input neighbourhood: A B C / D E F / G H I, with P/Q/R/S
            // two pixels above/left/right/below E. J K / L M is the output.
            let [a, b, c, d, e, f, g, h, i] = [
                sample(-1, -1),
                sample(0, -1),
                sample(1, -1),
                sample(-1, 0),
                sample(0, 0),
                sample(1, 0),
                sample(-1, 1),
                sample(0, 1),
                sample(1, 1),
            ];
            let [mut j, mut k, mut l, mut m] = [e; 4];
            if !all(e, [a, b, c, d, f, g, h, i]) {
                let [p, q, r, s] = [sample(0, -2), sample(-2, 0), sample(2, 0), sample(0, 2)];
                let [bl, dl, el, fl, hl] = [b, d, e, f, h].map(luma);
                // 1:1 edges, with luminance and context guards preserving
                // sharp corners and single-pixel features.
                if d == b
                    && none(d, [h, f])
                    && (el >= dl || e == a)
                    && [a, c, g].contains(&e)
                    && (el < dl || a != d || e != p || e != q)
                {
                    j = d;
                }
                if b == f
                    && none(b, [d, h])
                    && (el >= bl || e == c)
                    && [a, c, i].contains(&e)
                    && (el < bl || c != b || e != p || e != r)
                {
                    k = b;
                }
                if h == d
                    && none(h, [f, b])
                    && (el >= hl || e == g)
                    && [a, g, i].contains(&e)
                    && (el < hl || g != h || e != s || e != q)
                {
                    l = h;
                }
                if f == h
                    && none(f, [b, d])
                    && (el >= fl || e == i)
                    && [c, g, i].contains(&e)
                    && (el < fl || i != h || e != r || e != s)
                {
                    m = f;
                }
                // Crossings and triangle tips. These deliberately follow the
                // 1:1 rules and may replace an entire output half.
                if e != f && all(e, [c, i, d, q]) && all(f, [b, h]) && f != sample(3, 0) {
                    k = f;
                    m = f;
                }
                if e != d && all(e, [a, g, f, r]) && all(d, [b, h]) && d != sample(-3, 0) {
                    j = d;
                    l = d;
                }
                if e != h && all(e, [g, i, b, p]) && all(h, [d, f]) && h != sample(0, 3) {
                    l = h;
                    m = h;
                }
                if e != b && all(e, [a, c, h, s]) && all(b, [d, f]) && b != sample(0, -3) {
                    j = b;
                    k = b;
                }
                if bl < el && all(e, [g, h, i, s]) && none(e, [a, d, c, f]) {
                    j = b;
                    k = b;
                }
                if hl < el && all(e, [a, b, c, p]) && none(e, [d, g, i, f]) {
                    l = h;
                    m = h;
                }
                if fl < el && all(e, [a, d, g, q]) && none(e, [b, c, i, h]) {
                    k = f;
                    m = f;
                }
                if dl < el && all(e, [c, f, i, r]) && none(e, [b, a, g, h]) {
                    j = d;
                    l = d;
                }
                // 2:1 edges extend the already selected neighbouring output.
                if h != b {
                    if none(h, [a, e, c]) {
                        if all(h, [g, f, r]) && none(h, [d, sample(2, -1)]) {
                            l = m;
                        }
                        if all(h, [i, d, q]) && none(h, [f, sample(-2, -1)]) {
                            m = l;
                        }
                    }
                    if none(b, [i, g, e]) {
                        if all(b, [a, f, r]) && none(b, [d, sample(2, 1)]) {
                            j = k;
                        }
                        if all(b, [c, d, q]) && none(b, [f, sample(-2, 1)]) {
                            k = j;
                        }
                    }
                }
                if f != d {
                    if none(d, [i, e, c]) {
                        if all(d, [a, h, s]) && none(d, [b, sample(1, 2)]) {
                            j = l;
                        }
                        if all(d, [g, b, p]) && none(d, [h, sample(1, -2)]) {
                            l = j;
                        }
                    }
                    if none(f, [e, a, g]) {
                        if all(f, [c, h, s]) && none(f, [b, sample(-1, 2)]) {
                            k = m;
                        }
                        if all(f, [i, b, p]) && none(f, [h, sample(-1, -2)]) {
                            m = k;
                        }
                    }
                }
            }
            let at = (y * 2 * output_width + x * 2) * 4;
            output[at..at + 4].copy_from_slice(&j);
            output[at + 4..at + 8].copy_from_slice(&k);
            let at = at + output_width * 4;
            output[at..at + 4].copy_from_slice(&l);
            output[at + 4..at + 8].copy_from_slice(&m);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flat_color_stays_flat_and_size_doubles() {
        let color = [37, 92, 201, 128];
        assert_eq!(scale2x(3, 2, &color.repeat(6)), color.repeat(24));
        assert_eq!(scale2x(1, 1, &color), color.repeat(4));
        assert!(scale2x(0, 9, &[]).is_empty());
    }
    #[test]
    fn single_pixel_diagonal_matches_mmpx() {
        let mut input = [0; 9 * 9 * 4];
        for pixel in input.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        for i in 0..9 {
            input[(i * 9 + i) * 4..(i * 9 + i) * 4 + 4].copy_from_slice(&[255; 4]);
        }
        let output = scale2x(9, 9, &input);
        let (pixels, _) = output.as_chunks::<4>();
        // The published rules refine this one-source-pixel stroke to a
        // continuous three-pixel band at 2x, rather than nearest 2x2 steps.
        // Ignore the clamped endpoints; the diagonal stays connected.
        for y in 2..16 {
            let light: Vec<_> = (0..18)
                .filter(|&x| pixels[y * 18 + x] == [255; 4])
                .collect();
            assert_eq!(light, vec![y - 1, y, y + 1], "row {y}");
        }
    }
    #[test]
    fn alpha_is_part_of_color_and_palette_is_exact() {
        for palette in [
            [[10, 20, 30, 0], [10, 20, 30, 255]],
            [[1, 2, 3, 64], [9, 8, 7, 192]],
        ] {
            let input: Vec<_> = (0..35)
                .flat_map(|i| palette[usize::from(i % 3 == 0)])
                .collect();
            let output = scale2x(7, 5, &input);
            assert_eq!(output.len(), 14 * 10 * 4);
            assert!(
                output
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| palette.contains(pixel))
            );
            assert!(
                output
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| *pixel == palette[0])
            );
            assert!(
                output
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| *pixel == palette[1])
            );
        }
    }
    #[test]
    #[should_panic(expected = "tightly packed RGBA8")]
    fn rejects_incomplete_input() {
        scale2x(2, 2, &[0; 15]);
    }
}
