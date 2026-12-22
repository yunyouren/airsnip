// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. One state per window. The parent message loop owns all Win32 handles.
use super::*;
use super::{archive::History, backend::TextResult, controls::Edit, grid::Table, image::Images, tasks::Pending};
use crate::{
    overlay::geometry::{SelRect, in_rect},
    theme,
};
use windows::Win32::Graphics::Gdi::InvalidateRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    Tools,
    More,
    Pin,
    Close,
    Original,
    Format,
    Style,
    Copy,
    CopyImage,
    Save,
    Export,
    Translate,
    Again,
    Swap,
    Retry,
    Import,
    Paste,
    Add,
    AddClip,
    Undo,
    Color,
    Search,
    Upload,
    CancelSite,
    Link,
    CopyLink,
    SaveText,
    SaveImage,
    SaveHistory,
    History,
    Settings,
    Back,
    Clear,
    Delete(i64),
    Star(i64),
    Entry(i64),
    Fav,
    Previous,
    Next,
    Left,
    Right,
    Cell(usize, usize),
    Canvas,
}
pub(super) struct Card {
    pub hwnd: HWND,
    pub scale: f32,
    pub p: &'static Palette,
    pub opts: Recognition,
    pub tool: Option<Tool>,
    pub anchor: Option<Anchor>,
    pub w: i32,
    pub h: i32,
    pub title_hits: Vec<(SelRect, Act)>,
    pub hover: Option<Act>,
    pub pinned: bool,
    pub dirty: bool,
    pub copied: bool,
    pub stale: bool,
    pub manual_size: bool,
    pub preview: bool,
    pub status: String,
    pub problem: String,
    pub out: Edit,
    pub source: Edit,
    pub text: TextResult,
    pub layout: usize,
    pub to_zh: bool,
    pub images: Images,
    pub visual: visual::Site,
    pub math: Option<Photo>,
    pub table: Table,
    pub history: History,
    pub pending: Option<Pending>,
    pub revision: u64,
    pub preview_due: bool,
}
impl Card {
    pub fn new(hwnd: HWND, req: Option<Request>, cfg: Config, scale: f32) -> Option<Self> {
        let p = theme::palette(theme::resolve(cfg.theme));
        let tool = req.as_ref().map(|r| r.tool);
        let anchor = req.as_ref().map(|r| r.anchor);
        let opts = cfg.recognition;
        let mut images = Images::default();
        if let Some(r) = req {
            images.sources.push(r.image)
        }
        Some(Self {
            hwnd,
            scale,
            p,
            tool,
            anchor,
            w: 0,
            h: 0,
            title_hits: vec![],
            hover: None,
            pinned: false,
            dirty: false,
            copied: false,
            stale: false,
            manual_size: false,
            preview: false,
            status: String::new(),
            problem: String::new(),
            out: Edit::create(hwnd, scale, p)?,
            source: Edit::create(hwnd, scale, p)?,
            text: TextResult::default(),
            layout: usize::from(!opts.smart),
            to_zh: opts.direction != 2,
            opts,
            images,
            visual: visual::Site::default(),
            math: None,
            table: Table::default(),
            history: History::default(),
            pending: None,
            revision: 0,
            preview_due: false,
        })
    }
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Act> {
        self.title_hits
            .iter()
            .rev()
            .find(|(r, _)| in_rect(*r, x, y))
            .map(|&(_, a)| a)
    }
    pub fn find(&self, a: Act) -> SelRect {
        self.title_hits
            .iter()
            .find(|it| it.1 == a)
            .map(|it| it.0)
            .unwrap_or(rect(8, 8, 1, 1))
    }
    pub fn refresh(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
    pub fn notify(&mut self, text: &str) {
        self.status = text.to_owned();
        self.copied = false;
        unsafe {
            SetTimer(Some(self.hwnd), super::window::NOTICE, 2600, None);
        }
        self.refresh();
    }
    pub fn list(&self) -> bool {
        self.tool.is_none() && self.history.active.is_none()
    }
    pub fn photo(&self) -> bool {
        self.tool.is_some_and(Tool::photo)
    }
    pub fn focused_text(&self) -> String {
        let s = self.out.selection();
        if s.is_empty() && self.tool == Some(Tool::Translate) {
            self.source.selection()
        } else {
            s
        }
    }
    pub fn result(&self) -> String {
        if self.tool == Some(Tool::Table) {
            self.table.formatted()
        } else if self.photo() || self.list() {
            String::new()
        } else {
            self.out.text()
        }
    }
    pub fn can_dismiss(&self) -> bool {
        !self.pinned && !self.dirty && self.opts.dismiss && self.tool.is_some_and(|t| !t.photo())
    }
    pub fn clear_content(&mut self) {
        self.visual.editing = false;
        self.revision += 1;
        self.status.clear();
        self.problem.clear();
        self.table = Table::default();
        self.math = None;
        self.preview = false;
        self.dirty = false;
        self.stale = false;
        self.copied = false;
        self.hover = None;
        self.preview_due = false;
        self.out.readonly(false);
        self.source.readonly(false);
        self.out.set("");
        self.source.set("");
        self.images.reset();
        self.layout = usize::from(!self.opts.smart);
    }
    pub fn place(&mut self, reset: bool) {
        if !reset && self.manual_size {
            return;
        }
        let mut pos = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut pos);
        }
        let (x, y, w, h) = self.anchor.unwrap_or((pos.left, pos.top, 0, 0));
        let area = app::work_area_at(x + w / 2, y + h / 2);
        let (ww, hh) = (area.right - area.left, area.bottom - area.top);
        let (bw, bh) = match self.tool {
            None => (502, 472),
            Some(Tool::Table) => (620, 144 + 35 * (self.table.rows.len().clamp(4, 8) as i32)),
            Some(Tool::Translate) => (456, 328),
            Some(Tool::Formula) => (450, 302),
            Some(t) if t.photo() => (620, 446),
            _ => (438, 180),
        };
        let width = if reset { self.px(bw) } else { self.w }.min(ww - self.px(16)).max(1);
        let height = if !reset && matches!(self.tool, Some(Tool::Text | Tool::Code)) && self.problem.is_empty() {
            self.px(115 + 24 * self.out.lines().clamp(2, 14) + if self.preview { 136 } else { 0 })
        } else if !reset && self.tool == Some(Tool::Translate) {
            self.px(174
                + 2 * 26 * self.out.lines().max(self.source.lines()).clamp(2, 8)
                + if self.preview { 138 } else { 0 })
        } else {
            self.px(bh + if self.preview && self.tool.is_some() { 150 } else { 0 })
        }
        .min(hh - self.px(16))
        .max(1);
        let gap = self.px(10);
        let (left, top) = if self.anchor.is_some() {
            let below = y + h + gap;
            let above = y - height - gap;
            if below + height <= area.bottom {
                (x, below)
            } else if above >= area.top {
                (x, above)
            } else if x + w + gap + width <= area.right {
                (x + w + gap, y)
            } else if x - gap - width >= area.left {
                (x - gap - width, y)
            } else {
                (x, below)
            }
        } else if reset {
            (area.left + (ww - width) / 2, area.top + (hh - height) / 2)
        } else {
            (pos.left, pos.top)
        };
        self.w = width;
        self.h = height;
        let left = left.clamp(area.left, (area.right - width).max(area.left));
        let top = top.clamp(area.top, (area.bottom - height).max(area.top));
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, left, top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.rounded();
        self.arrange();
    }
}
