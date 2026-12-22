// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. The same layout drives native text controls, bitmap content and hit targets.
use super::{draw::Brush, tasks::Job, *};
use crate::overlay::geometry::SelRect as R;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};

impl Card {
    pub fn rounded(&self) {
        unsafe {
            let d = self.px(18);
            let region = CreateRoundRectRgn(0, 0, self.w + 1, self.h + 1, d, d);
            if SetWindowRgn(self.hwnd, Some(region), true) == 0 {
                let _ = DeleteObject(region.into());
            }
        }
    }
    pub fn content(&self) -> R {
        let pad = self.px(16);
        rect(pad, self.px(49), self.w - 2 * pad, self.h - self.px(106))
    }
    pub fn preview_area(&self) -> Option<R> {
        if !self.preview || self.photo() || self.list() {
            return None;
        }
        let r = self.content();
        let available = r.h - self.px(if self.tool == Some(Tool::Translate) { 146 } else { 64 });
        let h = (r.h * 43 / 100).min(self.px(165)).min(available);
        (h > self.px(24)).then(|| rect(r.x, r.y, r.w, h))
    }
    pub fn body(&self) -> R {
        let mut r = self.content();
        if let Some(pic) = self.preview_area() {
            r.y += pic.h + self.px(9);
            r.h -= pic.h + self.px(9);
        }
        r
    }
    pub fn front_loading(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| {
            matches!(
                p.job,
                Job::Ocr | Job::Table | Job::Tex | Job::Barcode | Job::Archive("get", _)
            )
        })
    }
    pub fn arrange(&mut self) {
        let mut src = None;
        let mut dst = None;
        let r = self.body();
        if self.visual.editing {
            let (url, field) = self.site_rects();
            src = Some(url);
            dst = field;
        } else if self.front_loading() || !self.problem.is_empty() || self.photo() {
        } else if self.list() {
            src = Some(rect(
                r.x + self.px(40) + self.history.search_label(self.scale),
                r.y + self.px(4),
                r.w - self.px(48) - self.history.search_label(self.scale),
                self.px(26),
            ));
        } else {
            match self.tool {
                Some(Tool::Translate) => {
                    let h = r.h / 2;
                    let title = self.px(27);
                    src = Some(rect(r.x + 1, r.y + title, r.w - 2, h - title - self.px(6)));
                    dst = Some(rect(
                        r.x + 1,
                        r.y + h + title + self.px(3),
                        r.w - 2,
                        h - title - self.px(3),
                    ));
                }
                Some(Tool::Formula) => {
                    let gap = self.px(11);
                    dst = Some(rect(r.x, r.y + r.h / 2 + gap, r.w, r.h - r.h / 2 - gap));
                }
                Some(Tool::Table) => {
                    if let Some((i, j)) = self.table.editing {
                        let row = self.px(35);
                        let cw = r.w / self.table.columns.max(1) as i32;
                        let x = r.x + j.saturating_sub(self.table.left) as i32 * cw;
                        let y = r.y + i.saturating_sub(self.table.top) as i32 * row;
                        dst = Some(rect(x + self.px(3), y + self.px(4), cw - self.px(6), row - self.px(8)));
                    }
                }
                _ => dst = Some(rect(r.x, r.y + self.px(3), r.w, r.h - self.px(4))),
            }
        }
        self.out.place(dst);
        self.source.place(src);
        self.refresh();
    }
    pub fn draw_body(&mut self, b: &mut Brush) {
        if self.visual.editing {
            self.draw_site(b);
            return;
        }
        let p = self.p;
        let r = self.body();
        if let Some(a) = self.preview_area()
            && let Some(im) = self.images.sources.first()
        {
            b.fill(a, 6, p.row_hover);
            b.picture(a, im, false);
        }
        if !self.problem.is_empty() || self.front_loading() {
            let note = if self.problem.is_empty() {
                L::Loading.t()
            } else {
                self.problem.as_str()
            };
            b.text(r, note, p.text_dim, false, true);
            return;
        }
        if self.list() {
            self.history.draw(b, r);
            if !self.opts.history && self.history.rows.is_empty() && !self.busy() && self.history.query.is_empty() {
                let mid = r.y + r.h / 2;
                let hint = if self.history.favorites {
                    L::StarHint
                } else {
                    L::Disabled
                };
                b.text(
                    rect(r.x, mid + self.px(19), r.w, self.px(29)),
                    hint.t(),
                    self.p.text_dim,
                    false,
                    true,
                );
            }
            return;
        }
        match self.tool {
            Some(Tool::Visual) => self.draw_visual_preview(b, r),
            Some(t) if t.photo() => self.images.draw(b, r, t),
            Some(Tool::Table) => self.table.draw(b, r),
            Some(Tool::Translate) => {
                let (src, dst) = if self.to_zh { (L::En, L::Zh) } else { (L::Zh, L::En) };
                let h = r.h / 2;
                let label = self.px(25);
                b.text(rect(r.x, r.y, r.w, label), src.t(), p.text_dim, false, false);
                b.line(r.x, r.y + h, r.w);
                b.text(
                    rect(r.x, r.y + h + self.px(3), r.w, label),
                    dst.t(),
                    p.text_dim,
                    false,
                    false,
                );
                if self.busy() {
                    b.text(
                        rect(r.x + self.px(88), r.y + h + self.px(3), r.w - self.px(88), label),
                        L::Loading.t(),
                        p.text_dim,
                        false,
                        false,
                    )
                }
            }
            Some(Tool::Formula) => {
                let frame = rect(r.x, r.y, r.w, r.h / 2);
                if let Some(ref math) = self.math {
                    b.fill(frame, 6, [255; 4]);
                    let pad = self.px(8);
                    b.picture(
                        rect(r.x + pad, r.y + pad, r.w - 2 * pad, frame.h - 2 * pad),
                        math,
                        false,
                    );
                } else {
                    b.fill(frame, 6, p.row_hover);
                    b.text(
                        frame,
                        if self.pending.is_some() {
                            L::Loading
                        } else {
                            L::MathFail
                        }
                        .t(),
                        p.text_dim,
                        false,
                        true,
                    );
                }
            }
            _ => {}
        }
    }
}
