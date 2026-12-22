// SPDX-License-Identifier: GPL-3.0-only
//! SYS-10. History list and detail share one native window.
use super::{card::Act, draw::Brush, tasks::Job, *};
use crate::overlay::geometry::SelRect as R;
type Entry = (i64, String, String, bool);
#[derive(Default)]
pub(super) struct History {
    pub active: Option<i64>,
    pub rows: Vec<Entry>,
    pub query: String,
    pub favorites: bool,
    pub top: usize,
    pub visible: usize,
    pub count: usize,
}
impl History {
    pub fn search_label(&self, scale: f32) -> i32 {
        crate::render::text::measure(
            L::Find.t(),
            &crate::render::text::FontSpec::new(super::controls::LABEL * scale),
        )
        .0
        .ceil() as i32
    }
    pub fn page(&mut self, a: Act) {
        match a {
            Act::Next if self.top + self.visible < self.count => self.top += self.visible,
            Act::Previous => self.top = self.top.saturating_sub(self.visible),
            _ => {}
        }
    }
    pub fn draw(&mut self, b: &mut Brush, r: R) {
        let s = b.px(34);
        let top = rect(r.x, r.y, r.w, s);
        crate::overlay::shape::rounded_rect(&mut b.pm, top, 6. * b.scale, [0; 4], Some(b.p.border));
        b.glyph(rect(r.x, r.y, s, s), Icon::Search, 19, b.p.text_dim);
        b.text(
            rect(r.x + s, r.y, self.search_label(b.scale), s),
            L::Find.t(),
            b.p.text_dim,
            false,
            false,
        );
        let y = r.y + s + b.px(7);
        let row = b.px(56);
        let query = self.query.trim().to_lowercase();
        let rows = self
            .rows
            .iter()
            .filter(|(_, stamp, text, star)| {
                (!self.favorites || *star)
                    && (query.is_empty() || text.to_lowercase().contains(&query) || stamp.contains(&query))
            })
            .collect::<Vec<_>>();
        self.count = rows.len();
        self.visible = ((r.h - 2 * s - b.px(8)) / row).max(1) as usize;
        if self.top >= self.count {
            self.top = self.count.saturating_sub(self.visible);
        }
        if self.count == 0 {
            let cy = r.y + r.h / 2;
            let label = if !query.is_empty() {
                L::NoMatches
            } else if self.favorites {
                L::NoFavs
            } else {
                L::Empty
            };
            b.glyph(
                rect(r.x, cy - b.px(53), r.w, s),
                if self.favorites { Icon::Star } else { Icon::Archive },
                30,
                b.p.text_dim,
            );
            b.text(rect(r.x, cy - b.px(16), r.w, s), label.t(), b.p.text, true, true);
            return;
        }
        for (k, &&(id, ref date, ref txt, star)) in rows.iter().skip(self.top).take(self.visible).enumerate() {
            let t = y + k as i32 * row;
            b.hit(rect(r.x, t, r.w - 2 * s, row), Act::Entry(id), false);
            let x = r.x + b.px(6);
            let w = r.w - 2 * s - b.px(14);
            let name = if txt.is_empty() { L::Capture.t() } else { txt.as_str() };
            b.text(rect(x, t + b.px(1), w, row / 2), name, b.p.text, true, false);
            b.text(
                rect(x, t + row / 2 - b.px(2), w, row / 2),
                date,
                b.p.text_dim,
                false,
                false,
            );
            let t2 = t + (row - s) / 2;
            b.button(rect(r.x + r.w - 2 * s, t2, s, s), Act::Star(id), Icon::Star, star);
            b.button(rect(r.x + r.w - s, t2, s, s), Act::Delete(id), Icon::Delete, false);
            b.line(r.x, t + row - 1, r.w);
        }
        let y = r.y + r.h - s;
        b.text(
            rect(r.x + b.px(5), y, r.w - 2 * s, s),
            &format!(
                "{}–{} / {}",
                self.top + 1,
                (self.top + self.visible).min(self.count),
                self.count
            ),
            b.p.text_dim,
            false,
            false,
        );
        if self.top > 0 {
            b.button(rect(r.x + r.w - 2 * s, y, s, s), Act::Previous, Icon::Up, false)
        }
        if self.top + self.visible < self.count {
            b.button(rect(r.x + r.w - s, y, s, s), Act::Next, Icon::Down, false)
        }
    }
}
impl Card {
    pub fn archive(&mut self, op: &'static str, id: i64) {
        if (op == "clear" && !confirm(self.hwnd, L::ConfirmClear.t()))
            || (op == "remove" && !confirm(self.hwnd, L::ConfirmDelete.t()))
        {
            return;
        }
        let data = if op == "add" {
            self.output_photo().into_iter().collect::<Vec<_>>()
        } else {
            vec![]
        };
        if op == "add" && data.is_empty() {
            return;
        }
        let text = self.result();
        let opts = self.opts.clone();
        self.launch(Job::Archive(op, id), move || backend::db(op, id, &text, &data, &opts))
    }
    pub fn archived(&mut self, op: &str, id: i64, r: backend::Response) -> Result<(), String> {
        match op {
            "add" => self.notify(L::Saved.t()),
            "get" => {
                let pic = r.picture().ok_or_else(|| L::Failed.t().to_owned())?;
                self.clear_content();
                self.history.active = Some(id);
                self.images.sources = vec![pic];
                self.preview = true;
                self.out.set(&r.text());
            }
            _ => {
                self.history.rows =
                    serde_json::from_value(r.meta["entries"].clone()).map_err(|_| L::Failed.t().to_owned())?;
                if op == "edit" {
                    self.dirty = false;
                    self.notify(L::Saved.t())
                } else if self.history.active.is_none() {
                    self.source.set(&self.history.query);
                }
            }
        }
        Ok(())
    }
    pub fn back(&mut self) {
        if self.dirty && !confirm(self.hwnd, L::Discard.t()) {
            return;
        }
        self.clear_content();
        self.tool = None;
        self.images.sources.clear();
        self.history.active = None;
        self.source.set(&self.history.query);
        self.archive("list", 0);
    }
}
