// SPDX-License-Identifier: GPL-3.0-only
//! PIN-7. Compare letterboxed sources. Interactive previews use the visible resolution.
use super::{L, Photo};
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Transform};
pub(super) const MODES: [L; 4] = [L::Swipe, L::Side, L::Blend, L::Diff];

fn dimensions(a: &Pixmap, b: &Pixmap, mode: usize) -> (u32, u32) {
    let w = if mode == 1 {
        a.width() + b.width()
    } else {
        a.width().max(b.width())
    };
    (w, a.height().max(b.height()))
}
fn layer(dst: &mut Pixmap, src: &Pixmap, x: f32, y: f32, s: f32, mode: usize, amount: f32) {
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        opacity: if mode == 2 { amount } else { 1.0 },

        ..Default::default()
    };
    dst.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &paint,
        Transform::from_scale(s, s).post_translate(x, y),
        None,
    );
}
pub(super) fn combine(src: &[Photo], mode: usize, amount: f32, bounds: Option<(i32, i32)>) -> Option<Photo> {
    let (a, b) = (src.first()?, src.last()?);
    let (w, h) = dimensions(a, b, mode);
    let scale = bounds
        .map(|(x, y)| (x as f32 / w as f32).min(y as f32 / h as f32).min(1.))
        .unwrap_or(1.);
    let (dw, dh) = (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    if u64::from(dw) * u64::from(dh) > 65_000_000 {
        return None;
    }
    let mut out = Pixmap::new(dw, dh)?;
    out.fill(Color::WHITE);
    let x = |im: &Pixmap| ((w - im.width()) as f32 * 0.5 * scale).round();
    let y = |im: &Pixmap| ((h - im.height()) as f32 * 0.5 * scale).round();
    layer(&mut out, a, if mode == 1 { 0. } else { x(a) }, y(a), scale, 0, 1.);
    match mode {
        0 | 3 => {
            let mut right = Pixmap::new(dw, dh)?;
            right.fill(Color::WHITE);
            layer(&mut right, b, x(b), y(b), scale, 0, 1.);
            let stride = dw as usize * 4;
            let start = ((dw as f32 * amount).round() as usize * 4).min(stride);
            for (dst, src) in out
                .data_mut()
                .chunks_exact_mut(stride)
                .zip(right.data().chunks_exact(stride))
            {
                if mode == 0 {
                    dst[start..].copy_from_slice(&src[start..]);
                } else {
                    let threshold = (amount * 255.).round() as u8;
                    for (a, b) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                        if a[..3].iter().zip(b).any(|(x, y)| x.abs_diff(*y) > threshold) {
                            a.copy_from_slice(&[255, 48, 85, 255]);
                        }
                    }
                }
            }
        }
        1 => layer(&mut out, b, (a.width() as f32 * scale).round(), y(b), scale, 0, 1.),
        _ => layer(&mut out, b, x(b), y(b), scale, mode, amount),
    }
    Some(std::sync::Arc::new(out))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn solid(c: Color) -> Photo {
        let mut pm = Pixmap::new(40, 20).unwrap();
        pm.fill(c);
        std::sync::Arc::new(pm)
    }
    #[test]
    fn comparison_modes_are_actual_pixels() {
        let data = [solid(Color::BLACK), solid(Color::WHITE)];
        let overlay = |m| combine(&data, m, 0.5, None).unwrap();
        assert_eq!(overlay(0).pixel(19, 8).unwrap().red(), 0);
        assert_eq!(overlay(0).pixel(20, 8).unwrap().red(), 255);
        assert_eq!(overlay(1).width(), 80);
        assert!((127..=128).contains(&overlay(2).pixel(11, 8).unwrap().red()));
        assert_eq!(overlay(3).pixel(11, 8).unwrap().red(), 255);
        assert_eq!(combine(&data, 3, 1., None).unwrap().pixel(11, 8).unwrap().red(), 0);
    }
}
