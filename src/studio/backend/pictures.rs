// SPDX-License-Identifier: GPL-3.0-only
//! PIN-7 and OCR-15. Work on premultiplied pixels until the final PNG.
use super::*;
use crate::{editor::Point, render::text};
use image::{GrayImage, Luma, RgbaImage, imageops};

pub(super) fn codes(im: &Photo) -> Result<Response, String> {
    let gray = im
        .pixels()
        .iter()
        .map(|p| {
            ((299 * p.red() as u32 + 587 * p.green() as u32 + 114 * p.blue() as u32) / 1000) as u8 + (255 - p.alpha())
        })
        .collect();
    let codes = rxing::helpers::detect_multiple_in_luma(gray, im.width(), im.height()).unwrap_or_default();
    let text = codes.iter().map(|c| c.getText()).collect::<Vec<_>>().join("\n");
    Ok(Response {
        meta: json!({"text":text}),
        blob: vec![],
    })
}
fn bounds(im: &Pixmap, trim: bool) -> (u32, u32, u32, u32) {
    let (w, h) = (im.width(), im.height());
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    if trim {
        for (i, p) in im.pixels().iter().enumerate() {
            if (299 * p.red() as u32 + 587 * p.green() as u32 + 114 * p.blue() as u32 + 500) / 1000 + 255
                - p.alpha() as u32
                >= 245
            {
                continue;
            }
            let (x, y) = (i as u32 % w, i as u32 / w);
            l = l.min(x);
            r = r.max(x + 1);
            t = t.min(y);
            b = b.max(y + 1);
        }
    }
    if r > l { (l, t, r - l, b - t) } else { (0, 0, w, h) }
}
fn label(out: &mut Pixmap, i: usize, x: f32, y: f32, light: bool) {
    let s = if i < 26 {
        format!("({})", (b'a' + i as u8) as char)
    } else {
        format!("({})", i + 1)
    };
    let font = text::FontSpec::new(22.);
    let (w, h) = text::measure(&s, &font);
    text::draw(
        out,
        Point::new(x - w / 2., y - h / 2.),
        &s,
        &font,
        if light { [22, 38, 54, 255] } else { [255; 4] },
        tiny_skia::Transform::identity(),
    );
}
pub(super) fn compose(m: &Value, images: &[Photo]) -> Result<Response, String> {
    let num = |key: &str| m[key].as_u64().unwrap_or_default().min(65535) as u32;
    let yes = |key: &str| m[key].as_bool() == Some(true);
    let large = || L::Large.t().to_owned();
    let n = images.len() as u32;
    if n == 0 || n > 65535 {
        return Err(large());
    }
    let cols = match num("cols") {
        0 => n,
        c => c.min(n),
    };
    let rows = n.div_ceil(cols);
    let (gap, pad, width) = (num("gap"), num("margin"), num("width"));
    let (mut w, mut h) = (0, 0);
    let mut dims = vec![];
    for im in images {
        let rect = bounds(im, yes("trim"));
        let (a, b) = if width == 0 {
            (rect.2, rect.3)
        } else {
            (
                width,
                (rect.3 as f64 * width as f64 / rect.2 as f64).round_ties_even().max(1.) as u32,
            )
        };
        if a as u64 * b as u64 > 65_000_000 {
            return Err(large());
        }
        w = w.max(a);
        h = h.max(b);
        dims.push((rect, a, b));
    }
    if yes("labels") {
        h += 36;
    }
    let side = |cells: u32, unit: u32| 2 * pad as u64 + cells as u64 * unit as u64 + (cells - 1) as u64 * gap as u64;
    let (cw, ch) = (side(cols, w), side(rows, h));
    if cw.saturating_mul(ch) > 65_000_000 {
        return Err(large());
    }
    let mut out = Pixmap::new(cw as u32, ch as u32).ok_or_else(large)?;
    let color = u32::from_str_radix(m["bg"].as_str().unwrap_or("ffffff").trim_start_matches('#'), 16).map_err(fail)?;
    let [_, red, green, blue] = color.to_be_bytes();
    out.fill(tiny_skia::Color::from_rgba8(red, green, blue, 255));
    for (i, (im, ((l, t, sw, sh), a, b))) in images.iter().zip(dims).enumerate() {
        let x = pad + i as u32 % cols * (w + gap) + (w - a) / 2;
        let y = pad + i as u32 / cols * (h + gap);
        let mut data = Vec::with_capacity((sw * sh * 4) as usize);
        for row in t..t + sh {
            let start = ((row * im.width() + l) * 4) as usize;
            data.extend_from_slice(&im.data()[start..start + sw as usize * 4]);
        }
        let mut img = RgbaImage::from_raw(sw, sh, data).ok_or_else(large)?;
        if sw != a {
            img = imageops::resize(&img, a, b, imageops::FilterType::Lanczos3);
        }
        let radius = num("radius").min(a / 2).min(b / 2) as f32;
        let mut shadow = if yes("shadow") {
            if (a + 32) as u64 * (b + 32) as u64 > 80_000_000 {
                return Err(large());
            }
            Some(GrayImage::new(a + 32, b + 32))
        } else {
            None
        };
        for (u, v, p) in img.enumerate_pixels_mut() {
            let dx = (radius - u.min(a - 1 - u) as f32 - 0.5).max(0.);
            let dy = (radius - v.min(b - 1 - v) as f32 - 0.5).max(0.);
            let alpha = if dx > 0. && dy > 0. {
                (radius + 0.5 - dx.hypot(dy)).clamp(0., 1.)
            } else {
                1.
            };
            let opacity = p[3];
            for c in &mut p.0 {
                *c = ((*c).min(opacity) as f32 * alpha).round() as u8;
            }
            if let Some(mask) = &mut shadow {
                mask.put_pixel(u + 16, v + 16, Luma([(86. * alpha) as u8]));
            }
        }
        if let Some(mask) = shadow {
            let blurred = imageops::blur(&mask, 6.);
            for (u, v, p) in blurred.enumerate_pixels() {
                let (xx, yy) = ((x + u).wrapping_sub(16), (y + v).wrapping_sub(12));
                if xx >= cw as u32 || yy >= ch as u32 {
                    continue;
                }
                let k = ((yy * cw as u32 + xx) * 4) as usize;
                for c in &mut out.data_mut()[k..k + 3] {
                    *c = (*c as u16 * (255 - p[0] as u16) / 255) as u8;
                }
            }
        }
        let pix = tiny_skia::PixmapRef::from_bytes(img.as_raw(), a, b).ok_or_else(large)?;
        out.draw_pixmap(
            x as i32,
            y as i32,
            pix,
            &Default::default(),
            tiny_skia::Transform::identity(),
            None,
        );
        if yes("labels") {
            label(
                &mut out,
                i,
                x as f32 + a as f32 / 2.,
                (y + h - 20) as f32,
                299 * red as u32 + 587 * green as u32 + 114 * blue as u32 > 128000,
            );
        }
    }
    Ok(Response {
        meta: json!({}),
        blob: out.encode_png().map_err(fail)?,
    })
}
