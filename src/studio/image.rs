// SPDX-License-Identifier: GPL-3.0-only
//! PIN-7. Non-destructive edits, measurements, color sampling and image combinations.
use super::{card::Act, draw::Brush, tasks::Job, *};
use crate::overlay::geometry::SelRect as R;
use serde_json::json;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};

#[derive(Clone)]
pub(super) struct Style {
    pub cols: usize,
    pub width: usize,
    pub margin: usize,
    pub radius: usize,
    pub gap: usize,
    pub shadow: bool,
    pub labels: bool,
    pub trim: bool,
    pub bg: String,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            cols: 1,
            width: 0,
            margin: 0,
            radius: 0,
            gap: 12,
            shadow: false,
            labels: false,
            trim: false,
            bg: "#FFFFFF".into(),
        }
    }
}
#[derive(Default)]
pub(super) struct Images {
    pub sources: Vec<Photo>,
    pub style: Style,
    pub output: Option<Photo>,
    pub mode: usize,
    pub split: f32,
    pub area: Option<R>,
    pub drag: Option<(i32, i32)>,
    pub sample: String,
    pub measurement: String,
    pub cache: Option<Photo>,
    pub size: (i32, i32),
}
impl Images {
    pub fn reset(&mut self) {
        *self = Self {
            sources: std::mem::take(&mut self.sources),
            split: 0.5,
            ..Default::default()
        }
    }
    pub fn current(&self) -> Option<Photo> {
        self.output.clone().or_else(|| self.sources.first().cloned())
    }
    pub fn multi(&self) -> bool {
        self.sources.len() >= 2
    }
    pub fn draw(&mut self, b: &mut Brush, r: R, tool: Tool) {
        let canvas = rect(r.x, r.y, r.w, r.h - b.px(31));
        b.fill(canvas, 6, b.p.row_hover);
        let compare = tool == Tool::Compare && self.multi();
        let photo = if compare {
            if self.cache.is_none() || self.size != (canvas.w, canvas.h) {
                self.size = (canvas.w, canvas.h);
                self.cache = compare::combine(&self.sources, self.mode, self.split, Some(self.size));
            }
            self.cache.clone()
        } else {
            self.current()
        };
        let Some(pic) = photo else { return };
        let pos = b.picture(canvas, &pic, false);
        self.area = Some(pos);
        b.hits.push((pos, Act::Canvas));
        if compare && matches!(self.mode, 0 | 2 | 3) {
            let x = pos.x + (self.split * pos.w as f32) as i32;
            if self.mode == 0 {
                b.fill(rect(x - 1, pos.y, 2, pos.h), 0, b.p.accent)
            }
            let grip = rect(x - b.px(13), pos.y + pos.h / 2 - b.px(13), b.px(26), b.px(26));
            b.fill(grip, 13, b.p.accent);
            b.glyph(grip, Icon::Swap, 18, [255; 4]);
        }
        let note = if tool == Tool::Compare {
            if !self.multi() {
                L::NeedTwo.t().to_owned()
            } else {
                let s = if self.mode == 3 {
                    format!("    {} {:.0}", L::Threshold.t(), self.split * 255.)
                } else if matches!(self.mode, 0 | 2) {
                    format!("    {:.0}%", self.split * 100.)
                } else {
                    String::new()
                };
                format!("{}{}", L::FirstLast.t(), s)
            }
        } else {
            let detail = if self.measurement.is_empty() {
                L::Ruler.t()
            } else {
                &self.measurement
            };
            format!("{} × {}   ·   {}", pic.width(), pic.height(), detail)
        };
        let y = canvas.y + canvas.h + b.px(2);
        b.text(
            rect(r.x, y, r.w - b.px(102), b.px(29)),
            &note,
            b.p.text_dim,
            false,
            false,
        );
        if !self.sample.is_empty() && !compare {
            b.text_button(
                rect(r.x + r.w - b.px(98), y, b.px(98), b.px(29)),
                Act::Color,
                &self.sample,
            );
        }
    }
}
impl Card {
    pub fn output_photo(&self) -> Option<Photo> {
        if self.tool == Some(Tool::Compare) && self.images.multi() {
            compare::combine(&self.images.sources, self.images.mode, self.images.split, None)
        } else {
            self.images.current()
        }
    }
    pub fn compose(&mut self) {
        let combine = self.tool == Some(Tool::Combine);
        let s = &self.images.style;
        let photos = self
            .images
            .sources
            .iter()
            .take(if combine { usize::MAX } else { 1 })
            .cloned()
            .collect::<Vec<_>>();
        let meta = json!({"op":"compose","cols":s.cols,"width":s.width,"margin":s.margin,"gap":s.gap,
            "labels":combine&&s.labels,"bg":s.bg,"radius":s.radius,"shadow":s.shadow,"trim":s.trim});
        self.launch(Job::Compose, move || backend::request(meta, &photos));
    }
    pub fn canvas_down(&mut self, x: i32, y: i32) {
        if self.busy() {
            return;
        }
        self.images.drag = Some((x, y));
        unsafe {
            SetCapture(self.hwnd);
        }
        self.canvas_move(x, y);
    }
    pub fn canvas_move(&mut self, x: i32, y: i32) {
        let im = &mut self.images;
        let (Some((start_x, start_y)), Some(r)) = (im.drag, im.area) else {
            return;
        };
        if self.tool == Some(Tool::Compare) {
            if im.multi() && matches!(im.mode, 0 | 2 | 3) {
                im.split = ((x - r.x) as f32 / r.w as f32).clamp(0., 1.);
                im.cache = None;
                self.refresh();
            }
            return;
        }
        let Some(source) = im.current() else { return };
        let scale =
            |v: i32, w: u32, d: i32| ((i64::from(v) * i64::from(w) / i64::from(d)).clamp(0, i64::from(w) - 1)) as u32;
        let cx = scale(x - r.x, source.width(), r.w);
        let cy = scale(y - r.y, source.height(), r.h);
        if let Some(px) = source.pixel(cx, cy) {
            let color = px.demultiply();
            im.sample = format!("#{:02X}{:02X}{:02X}", color.red(), color.green(), color.blue());
        }
        let dx = cx.abs_diff(scale(start_x - r.x, source.width(), r.w));
        let dy = cy.abs_diff(scale(start_y - r.y, source.height(), r.h));
        im.measurement = if dx + dy > 0 {
            format!("{dx} × {dy} px    {:.1} px", (dx as f32).hypot(dy as f32))
        } else {
            format!("({cx}, {cy})")
        };
        self.refresh();
    }
    pub fn canvas_up(&mut self, x: i32, y: i32) {
        if let Some((sx, sy)) = self.images.drag.take() {
            if self.tool != Some(Tool::Compare)
                && sx.abs_diff(x) + sy.abs_diff(y) <= 3
                && !self.images.sample.is_empty()
            {
                self.dispatch(Act::Color);
            }
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }
}
