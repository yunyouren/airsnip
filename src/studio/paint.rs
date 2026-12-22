// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. One toolbar header and one context-sensitive footer.
use super::{card::Act, draw::Brush, *};
use windows::Win32::Graphics::Gdi::*;
pub(super) const LAYOUTS: [L; 4] = [L::Smart, L::Raw, L::One, L::Space];

impl Card {
    pub fn paint(&mut self) {
        let mut ps = PAINTSTRUCT::default();
        unsafe {
            let dc = BeginPaint(self.hwnd, &mut ps);
            if let Some(mut b) = Brush::new(self) {
                self.draw_header(&mut b);
                self.draw_body(&mut b);
                self.draw_footer(&mut b);
                self.title_hits = b.hits;
                for bytes in b.pm.data_mut().chunks_exact_mut(4) {
                    bytes.swap(0, 2)
                }
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: self.w,
                        biHeight: -self.h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                StretchDIBits(
                    dc,
                    0,
                    0,
                    self.w,
                    self.h,
                    0,
                    0,
                    self.w,
                    self.h,
                    Some(b.pm.data().as_ptr().cast()),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
            let _ = EndPaint(self.hwnd, &ps);
        }
    }
    fn draw_header(&self, b: &mut Brush) {
        if self.visual.editing {
            b.text(
                rect(self.px(16), self.px(6), self.w - self.px(32), self.px(32)),
                L::CustomSite.t(),
                self.p.text,
                true,
                false,
            );
            b.line(self.px(14), self.px(43), self.w - self.px(28));
            return;
        }
        let pad = self.px(8);
        let side = self.px(32);
        let y = self.px(6);
        let mut right = self.w - pad;
        let mut add = |b: &mut Brush, a, ic, active| {
            right -= side;
            b.button(rect(right, y, side, side), a, ic, active);
            right -= self.px(2);
        };
        add(b, Act::Close, Icon::Cross, false);
        add(b, Act::More, Icon::More, false);
        add(b, Act::Pin, Icon::Pin, self.pinned);
        if self.list() {
            add(b, Act::Fav, Icon::Star, self.history.favorites)
        } else if self.photo() {
            if matches!(self.tool, Some(Tool::Combine | Tool::Compare)) {
                add(b, Act::Add, Icon::Plus, false)
            }
        } else {
            add(b, Act::Original, Icon::Picture, self.preview)
        }
        let mut left = pad;
        if self.history.active.is_some() {
            b.text_button(rect(left, y, side, side), Act::Back, "←");
            left += side;
        }
        let ic = self.tool.map_or(Icon::Archive, Tool::icon);
        let title = match self.tool {
            Some(Tool::Text) => L::Result,
            Some(Tool::Translate) => L::Translate,
            Some(t) => t.label(),
            None if self.history.favorites => L::Favs,
            None => L::History,
        }
        .t();
        let dropdown = !self.list();
        let w = (b.length(title, true) + side + self.px(if dropdown { 26 } else { 6 })).min(right - left);
        if dropdown {
            b.hit(rect(left, y, w, side), Act::Tools, false)
        }
        b.glyph(
            rect(left, y, side, side),
            ic,
            22,
            if self.p.bg[0] < 100 {
                [120, 179, 255, 255]
            } else {
                self.p.accent
            },
        );
        let end = if dropdown { self.px(22) } else { 0 };
        b.text(
            rect(left + side + self.px(2), y, w - side - end, side),
            title,
            self.p.text,
            true,
            false,
        );
        if dropdown {
            b.glyph(rect(left + w - end, y, end, side), Icon::Down, 16, self.p.text_dim)
        }
        b.line(self.px(14), self.px(43), self.w - self.px(28));
    }
    fn draw_footer(&self, b: &mut Brush) {
        let mut x = self.px(10);
        let mut right = self.w - self.px(13);
        let y = self.h - self.px(42);
        let h = self.px(32);
        b.line(self.px(14), y - self.px(9), self.w - self.px(28));
        if self.front_loading() || self.busy() && self.tool == Some(Tool::Translate) {
            return;
        }
        if self.busy() {
            b.text(rect(x, y, right - x, h), L::Loading.t(), self.p.text_dim, false, true);
            return;
        }
        let (a, label, ic) = match self.tool {
            _ if !self.problem.is_empty() => (Act::Retry, L::Retry, Icon::Redo),
            None if self.list() => (Act::Import, L::Open, Icon::Picture),
            None if self.dirty => (Act::Save, L::Save, Icon::Save),
            None if self.out.text().is_empty() => (Act::CopyImage, L::CopyImage, Icon::Copy),
            Some(Tool::Translate) if self.stale => (Act::Again, L::Again, Icon::Translate),
            Some(Tool::Translate) => (Act::Copy, L::CopyResult, Icon::Copy),
            Some(Tool::Formula) => (Act::Copy, L::CopyTex, Icon::Copy),
            Some(Tool::Visual) if self.visual.editing => (Act::Upload, L::Save, Icon::Save),
            Some(Tool::Visual) if self.visual.paste() => (Act::Upload, L::CopyOpen, Icon::Copy),
            Some(Tool::Visual) => (Act::Upload, L::Upload, Icon::Search),
            Some(t) if t.photo() => (Act::CopyImage, L::CopyImage, Icon::Copy),
            _ => (Act::Copy, L::Copy, Icon::Copy),
        };
        let copied = a == Act::Copy && self.copied;
        let min = if a == Act::Copy {
            b.length(L::Copied.t(), false)
        } else {
            0
        };
        let cw = b.length(label.t(), false).max(min) + self.px(48);
        right -= cw;
        let (caption, icon) = if copied { (L::Copied, Icon::Check) } else { (label, ic) };
        b.primary(rect(right, y, cw, h), a, caption.t(), icon);
        right -= self.px(6);
        if self.problem.is_empty() {
            let action = match self.tool {
                Some(Tool::Text) if !self.opts.hidden.contains(&Tool::Translate) => {
                    Some((Act::Translate, Icon::Translate, L::Translate))
                }
                Some(Tool::Table) => Some((Act::Export, Icon::Save, L::Spreadsheet)),
                Some(Tool::Code) if self.first_link().is_some() => Some((Act::Link, Icon::Arrow, L::OpenLink)),
                None if self.list() => Some((Act::Paste, Icon::Plus, L::Paste)),
                Some(Tool::Visual) if self.visual.editing => Some((Act::CancelSite, Icon::Cross, L::CancelSite)),
                Some(Tool::Visual) => None,
                Some(t) if t.photo() => Some((Act::Save, Icon::Save, L::Save)),
                _ => None,
            };
            if let Some((act, icon, name)) = action {
                let wide = b.length(name.t(), false) + self.px(44);
                let show = right - x - wide >= self.px(if self.tool == Some(Tool::Combine) { 190 } else { 106 });
                let size = if show { wide } else { h };
                right -= size;
                let r = rect(right, y, size, h);
                b.hit(r, act, false);
                b.glyph(rect(right, y, h, h), icon, 20, self.p.icon);
                if show {
                    b.text(rect(right + h, y, size - h, h), name.t(), self.p.text, false, false);
                }
                right -= self.px(4);
            }
        }
        let tip = self.tip();
        let note = if let Some(t) = tip {
            t.t()
        } else if copied {
            ""
        } else {
            self.status.as_str()
        };
        if !self.problem.is_empty() || (!note.is_empty() && b.length(note, false) > right - x - self.px(120)) {
            b.text(
                rect(x + self.px(5), y, right - x - self.px(8), h),
                note,
                self.p.text_dim,
                false,
                false,
            );
            return;
        }
        let menu = match self.tool {
            Some(Tool::Visual) => Some((Act::Format, self.visual.caption())),
            Some(Tool::Text) => Some((Act::Format, LAYOUTS[self.layout].t())),
            Some(Tool::Table) => Some((Act::Format, grid::FORMATS[self.table.format])),
            Some(Tool::Image) => Some((Act::Style, L::Style.t())),
            Some(Tool::Combine) => Some((
                Act::Format,
                match self.images.style.cols {
                    0 => L::Horizontal,
                    1 => L::Vertical,
                    _ => L::Grid,
                }
                .t(),
            )),
            Some(Tool::Compare) => Some((Act::Format, compare::MODES[self.images.mode].t())),
            _ => None,
        };
        if let Some((act, s)) = menu {
            let w = (b.length(s, false) + self.px(36)).min(right - x);
            b.dropdown(rect(x, y, w, h), act, s);
            x += w + self.px(5);
            if self.tool == Some(Tool::Combine) {
                let w = b.length(L::Style.t(), false) + self.px(30);
                b.dropdown(rect(x, y, w, h), Act::Style, L::Style.t());
                x += w + self.px(4);
            }
        } else if self.tool == Some(Tool::Translate) {
            let lang = if self.to_zh { L::EnZh } else { L::ZhEn }.t();
            let w = (b.length(lang, false) + self.px(46)).min(right - x);
            b.hit(rect(x, y, w, h), Act::Swap, false);
            b.text(rect(x + self.px(5), y, w - h, h), lang, self.p.text, false, false);
            b.glyph(rect(x + w - h, y, h, h), Icon::Swap, 19, self.p.icon);
            x += w;
        }
        let message = if !note.is_empty() {
            note
        } else if self.list() && !self.opts.history && !self.history.rows.is_empty() {
            L::Disabled.t()
        } else if self.tool == Some(Tool::Formula) {
            "LaTeX"
        } else if self.tool == Some(Tool::Table) {
            L::EditHint.t()
        } else {
            ""
        };
        b.text(
            rect(x + self.px(5), y, right - x - self.px(10), h),
            message,
            self.p.text_dim,
            false,
            false,
        );
    }
    fn tip(&self) -> Option<L> {
        use Act::*;
        Some(match self.hover? {
            Close => L::Close,
            Original => {
                if self.preview {
                    L::Hide
                } else {
                    L::Preview
                }
            }
            More => L::More,
            Pin => {
                if self.pinned {
                    L::Unpin
                } else {
                    L::Pin
                }
            }
            Again => L::Again,
            Previous => L::Prev,
            Next => L::Next,
            Color => L::CopyColor,
            Delete(_) => L::Delete,
            Fav | Star(_) => L::Favs,
            Add => L::Add,
            Swap => L::Swap,
            _ => return None,
        })
    }
}
