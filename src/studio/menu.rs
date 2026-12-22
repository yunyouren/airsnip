// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. Secondary choices reuse the native AirSnip popover.
use super::{card::Act, paint::LAYOUTS, *};
use crate::app::popmenu::Item;
impl Card {
    pub fn popup(&self, anchor: Act, options: Vec<(&'static str, Option<Icon>, bool)>) -> Option<usize> {
        let items = options
            .into_iter()
            .enumerate()
            .map(|(id, (text, icon, separator_before))| Item {
                id,
                text,
                icon,
                separator_before,
            })
            .collect();
        popmenu::anchored(
            self.hwnd,
            items,
            self.p,
            Some(native_anchor(self.hwnd, self.find(anchor))),
        )
    }
    pub fn more(&self) -> Option<Act> {
        use Act::*;
        let mut opts = vec![];
        let mut add = |a: Act, l: L, ic: Icon, sep| opts.push((a, l.t(), Some(ic), sep));
        if self.list() {
            if !self.history.rows.is_empty() {
                add(Clear, L::Clear, Icon::Delete, false);
            }
        } else {
            let multi = matches!(self.tool, Some(Tool::Compare | Tool::Combine));
            if multi {
                add(Add, L::Add, Icon::Plus, false);
                add(AddClip, L::AddClip, Icon::Picture, false);
                if self.images.multi() {
                    add(Undo, L::RemoveLast, Icon::Undo, false)
                }
            }
            if !self.photo() {
                if self.tool != Some(Tool::Table) {
                    if self.first_link().is_some() {
                        if self.tool != Some(Tool::Code) {
                            add(Link, L::OpenLink, Icon::Arrow, false);
                        }
                        add(CopyLink, L::CopyLink, Icon::Copy, false);
                    }
                    add(Search, L::Search, Icon::Search, false)
                }
                add(SaveText, L::SaveText, Icon::Save, false);
                add(CopyImage, L::CopyImage, Icon::Copy, true);
            }
            add(SaveImage, L::SaveImage, Icon::Save, false);
            if !multi {
                add(Import, L::Open, Icon::Picture, true);
                add(Paste, L::Paste, Icon::Plus, false);
            }
            if self.tool.is_some() {
                add(SaveHistory, L::HistoryAdd, Icon::Archive, true);
                add(History, L::History, Icon::Star, false);
            } else {
                add(Back, L::Back, Icon::Archive, true)
            }
        }
        add(
            Settings,
            L::Settings,
            Icon::More,
            !self.list() || !self.history.rows.is_empty(),
        );
        self.popup(Act::More, opts.iter().map(|&(_, s, i, b)| (s, i, b)).collect())
            .map(|i| opts[i].0)
    }
    pub fn format(&mut self) {
        let (labels, active): (Vec<_>, usize) = match self.tool {
            Some(Tool::Text) => (LAYOUTS.iter().map(|l| l.t()).collect(), self.layout),
            Some(Tool::Table) => (grid::FORMATS.to_vec(), self.table.format),
            Some(Tool::Compare) => (compare::MODES.iter().map(|l| l.t()).collect(), self.images.mode),
            Some(Tool::Combine) => (
                vec![L::Horizontal.t(), L::Vertical.t(), L::Grid.t()],
                self.images.style.cols.min(2),
            ),
            _ => return,
        };
        let items = labels
            .into_iter()
            .enumerate()
            .map(|(i, text)| (text, (i == active).then_some(Icon::Check), false))
            .collect();
        let Some(i) = self.popup(Act::Format, items) else {
            return;
        };
        self.copied = false;
        self.status.clear();
        match self.tool {
            Some(Tool::Text) => {
                if i < 2 && self.dirty && !confirm(self.hwnd, L::Discard.t()) {
                    return;
                }
                let text = match i {
                    0 => self.text.smart.clone(),
                    1 => self.text.raw.clone(),
                    2 => self
                        .out
                        .text()
                        .lines()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" "),
                    _ => self
                        .out
                        .text()
                        .chars()
                        .filter(|&c| c == '\n' || !c.is_whitespace())
                        .collect(),
                };
                self.layout = i;
                self.out.set(&text);
                if i < 2 {
                    self.dirty = false
                }
                self.place(false);
            }
            Some(Tool::Table) => self.table.format = i,
            Some(Tool::Compare) => {
                self.images.mode = i;
                self.images.cache = None;
            }
            Some(Tool::Combine) => {
                self.images.style.cols = i;
                self.compose();
            }
            _ => {}
        }
    }
    pub fn switch(&mut self, tool: Tool) {
        if self.tool == Some(tool) {
            return;
        }
        let from_text = self.tool == Some(Tool::Text) && tool == Tool::Translate;
        let source = from_text.then(|| self.out.text()).filter(|s| !s.trim().is_empty());
        let keep_edits = self.dirty;
        let from_translation = self.tool == Some(Tool::Translate) && tool == Tool::Text;
        let original = from_translation
            .then(|| self.source.text())
            .filter(|s| !s.trim().is_empty());
        if self.dirty && !from_text && !confirm(self.hwnd, L::Discard.t()) {
            return;
        }
        self.clear_content();
        self.history.active = None;
        self.tool = Some(tool);
        self.place(true);
        if let Some(s) = source {
            self.dirty = keep_edits;
            self.source.set(&s);
            self.to_zh = tasks::direction(self.opts.direction, &s);
            self.translate();
        } else if let Some(s) = original {
            self.out.set(&s);
            self.dirty = s != self.text.text;
            self.place(false);
        } else {
            self.begin();
        }
    }
}
