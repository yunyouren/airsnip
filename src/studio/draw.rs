// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. Use the toolbar glyphs, DirectWrite and the shared theme throughout.
use super::{
    card::Act,
    controls::{LABEL, TITLE},
    *,
};
use crate::{
    editor::Point,
    overlay::{geometry::SelRect as R, shape::rounded_rect},
    render::{icon, text as dwrite},
};
use tiny_skia::{Color, FilterQuality, PixmapPaint, Transform};
type Ink = [u8; 4];
pub(super) struct Brush {
    pub pm: Pixmap,
    pub p: &'static Palette,
    pub hits: Vec<(R, Act)>,
    pub hover: Option<Act>,
    pub scale: f32,
}
impl Brush {
    pub fn new(c: &Card) -> Option<Self> {
        let mut pm = Pixmap::new(c.w.try_into().ok()?, c.h.try_into().ok()?)?;
        let [r, g, b, _] = c.p.bg;
        pm.fill(Color::from_rgba8(r, g, b, 255));
        rounded_rect(&mut pm, rect(0, 0, c.w, c.h), 9. * c.scale, [0; 4], Some(c.p.border));
        Some(Self {
            pm,
            p: c.p,
            hits: vec![],
            hover: c.hover,
            scale: c.scale,
        })
    }
    pub fn px(&self, x: i32) -> i32 {
        (x as f32 * self.scale).round() as i32
    }
    pub fn fill(&mut self, r: R, rad: i32, color: Ink) {
        if rad == 0 {
            if let Some(box_) = tiny_skia::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32) {
                self.pm.fill_rect(
                    box_,
                    &crate::overlay::shape::paint_of(color),
                    Transform::identity(),
                    None,
                );
            }
        } else {
            rounded_rect(&mut self.pm, r, rad as f32 * self.scale, color, None);
        }
    }
    pub fn line(&mut self, x: i32, y: i32, w: i32) {
        self.fill(rect(x, y, w, 1), 0, self.p.divider)
    }
    pub fn glyph(&mut self, r: R, ic: Icon, size: i32, ink: Ink) {
        icon::draw(
            &mut self.pm,
            ic,
            (r.x + r.w / 2) as f32,
            (r.y + r.h / 2) as f32,
            size as f32 * self.scale,
            ink,
        );
    }
    fn spec(&self, title: bool) -> dwrite::FontSpec {
        let mut f = dwrite::FontSpec::new(if title { TITLE } else { LABEL } * self.scale);
        f.bold = title;
        f
    }
    pub fn length(&self, s: &str, title: bool) -> i32 {
        dwrite::measure(s, &self.spec(title)).0.ceil() as i32
    }
    pub fn text(&mut self, r: R, s: &str, color: Ink, bold: bool, center: bool) {
        if s.is_empty() || r.w < self.px(12) {
            return;
        }
        let f = self.spec(bold);
        let s = s.chars().take(320).collect::<String>().replace(['\n', '\r', '\t'], " ");
        let mut label = s.as_str();
        let mut short = String::new();
        let mut len = dwrite::measure(label, &f).0;
        if len > r.w as f32 {
            let bisect = label.char_indices().map(|(i, _)| i).collect::<Vec<_>>();
            let end = bisect.partition_point(|&i| dwrite::measure(&format!("{}…", &label[..i]), &f).0 <= r.w as f32);
            short.push_str(&label[..bisect[end.saturating_sub(1)]]);
            short.push('…');
            label = &short;
            len = dwrite::measure(label, &f).0;
        }
        let x = r.x + if center { (r.w - len.round() as i32) / 2 } else { 0 };
        let y = r.y + (r.h - (f.size * 1.23).round() as i32) / 2;
        dwrite::draw(
            &mut self.pm,
            Point::new(x as f32, y as f32),
            label,
            &f,
            color,
            Transform::identity(),
        );
    }
    pub fn hit(&mut self, r: R, a: Act, active: bool) {
        self.hits.push((r, a));
        if active {
            self.fill(r, 6, self.p.accent_soft)
        } else if self.hover == Some(a) {
            self.fill(r, 6, self.p.row_hover)
        }
    }
    pub fn button(&mut self, r: R, a: Act, ic: Icon, active: bool) {
        self.hit(r, a, active);
        self.glyph(
            r,
            ic,
            21,
            if active && self.p.bg[0] > 130 {
                self.p.accent
            } else {
                self.p.icon
            },
        );
    }
    pub fn text_button(&mut self, r: R, a: Act, s: &str) {
        self.hit(r, a, false);
        self.text(r, s, self.p.text, false, true);
    }
    pub fn dropdown(&mut self, r: R, a: Act, s: &str) {
        self.hit(r, a, false);
        let pad = self.px(8);
        let arrow = self.px(19);
        self.text(
            rect(r.x + pad, r.y, r.w - arrow - pad, r.h),
            s,
            self.p.text,
            false,
            false,
        );
        self.glyph(
            rect(r.x + r.w - arrow - pad / 2, r.y, arrow, r.h),
            Icon::Down,
            16,
            self.p.text_dim,
        );
    }
    pub fn primary(&mut self, r: R, a: Act, s: &str, ic: Icon) {
        self.hits.push((r, a));
        self.fill(r, 6, self.p.accent);
        if self.hover == Some(a) {
            self.fill(r, 6, [0, 0, 0, 28])
        }
        let pad = self.px(10);
        let ix = self.px(22);
        self.glyph(rect(r.x + pad, r.y, ix, r.h), ic, 19, [255; 4]);
        self.text(
            rect(r.x + pad + ix + self.px(4), r.y, r.w - 2 * pad - ix - self.px(4), r.h),
            s,
            [255; 4],
            false,
            true,
        );
    }
    pub fn picture(&mut self, r: R, im: &Pixmap, upscale: bool) -> R {
        let scale = (r.w as f32 / im.width() as f32)
            .min(r.h as f32 / im.height() as f32)
            .min(if upscale { 8. } else { 1. });
        let w = (scale * im.width() as f32).round() as i32;
        let h = (scale * im.height() as f32).round() as i32;
        let (x, y) = (r.x + (r.w - w) / 2, r.y + (r.h - h) / 2);
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        self.pm.draw_pixmap(
            0,
            0,
            im.as_ref(),
            &paint,
            Transform::from_scale(scale, scale).post_translate(x as f32, y as f32),
            None,
        );
        rect(x, y, w, h)
    }
}
