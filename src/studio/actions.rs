// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14/15. Commands are local unless the user confirms a specific URL or search.
use super::{card::Act, tasks::Job, *};
use crate::{app::filedlg, output};
use serde_json::json;
impl Card {
    pub fn dispatch(&mut self, a: Act) {
        use Act::*;
        if self.visual.editing {
            match a {
                Upload => self.save_site(),
                Format => self.site_menu(),
                CancelSite | Close => self.finish_site(),
                _ => return,
            }
            self.arrange();
            return;
        }
        self.hover = None;
        if self.busy() && !matches!(a, Close | Pin) {
            return;
        }
        if self.pending.is_some()
            && !matches!(
                a,
                Pin | Close | Copy | Original | More | SaveText | SaveImage | CopyImage | Search
            )
        {
            self.pending = None;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), super::window::POLL);
            }
        }
        self.table.finish(&mut self.out, true);
        match a {
            Close => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Pin => {
                self.pinned = !self.pinned;
                let layer = if self.pinned { HWND_TOPMOST } else { HWND_NOTOPMOST };
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(layer),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
            Tools => {
                let at = native_anchor(self.hwnd, self.find(a));
                if let Some(tool) = choose_tool(self.hwnd, self.p, at) {
                    self.switch(tool)
                }
            }
            More => {
                if let Some(act) = self.more() {
                    self.dispatch(act)
                }
            }
            Original => {
                self.preview = !self.preview;
                self.place(false)
            }
            Format if self.tool == Some(Tool::Visual) => self.site_menu(),
            Format => self.format(),
            CancelSite => {}
            Style => self.options(),
            Copy => self.copy_result(),
            Color => self.copy_string(&self.images.sample.clone()),
            CopyImage => {
                let ok = self
                    .output_photo()
                    .is_some_and(|im| output::copy_to_clipboard(&im).is_ok());
                self.notify(if ok { L::Copied } else { L::ClipboardFail }.t());
            }
            Save if self.history.active.is_some() => self.archive("edit", self.history.active.unwrap_or_default()),
            Save | SaveImage => self.save_image(),
            SaveText => self.save_text(),
            Export => self.excel(),
            Translate => self.switch(Tool::Translate),
            Again => self.translate(),
            Swap => {
                let s = self.out.text();
                if !self.stale && !s.trim().is_empty() {
                    self.source.set(&s)
                }
                self.to_zh = !self.to_zh;
                self.translate();
            }
            Retry => {
                self.problem.clear();
                if self.tool.is_none() {
                    self.back()
                } else {
                    self.text = Default::default();
                    self.begin()
                }
            }
            Import | Paste | Add | AddClip => self.input(a),
            Undo => {
                if self.images.multi() {
                    self.images.sources.pop();
                }
                self.images.output = None;
                self.images.cache = None;
                if self.tool == Some(Tool::Combine) {
                    self.compose()
                }
            }
            Search => self.search(),
            Upload => self.visual_search(),
            Link | CopyLink => {
                if let Some(s) = self.first_link() {
                    if a == CopyLink {
                        self.copy_string(&s)
                    } else {
                        self.follow(&s)
                    }
                }
            }
            SaveHistory => self.archive("add", 0),
            History => open_history(),
            Back => self.back(),
            Settings => {
                if let Some(h) = app::main_window() {
                    unsafe {
                        let _ = PostMessageW(Some(h), WM_COMMAND, WPARAM(app::IDM_SETTINGS), LPARAM(0));
                    }
                }
            }
            Clear => self.archive("clear", 0),
            Delete(id) => self.archive("remove", id),
            Star(id) => self.archive("star", id),
            Entry(id) => self.archive("get", id),
            Fav => {
                self.history.favorites = !self.history.favorites;
                self.history.top = 0;
            }
            Previous | Next | Left | Right => {
                if self.list() {
                    self.history.page(a)
                } else {
                    self.table.page(a)
                }
            }
            Cell(i, j) => self.edit_cell(i, j),
            Canvas => {}
        }
        self.arrange();
    }
    fn input(&mut self, a: Act) {
        let more = matches!(a, Act::Add | Act::AddClip);
        if !more && self.dirty && !confirm(self.hwnd, L::Discard.t()) {
            return;
        }
        let pic = if matches!(a, Act::Paste | Act::AddClip) {
            let Ok(im) = crate::pin::clipboard::read_image() else {
                self.notify(L::NoImage.t());
                return;
            };
            Arc::new(im)
        } else {
            let Some(path) = filedlg::pick_image_file(self.hwnd) else {
                return;
            };
            let Some(im) = crate::render::image_asset::load(&path.to_string_lossy()) else {
                self.notify(L::InvalidImage.t());
                return;
            };
            im
        };
        if more {
            self.images.sources.push(pic);
            self.images.cache = None;
            if self.tool == Some(Tool::Combine) {
                self.compose()
            }
        } else {
            self.clear_content();
            self.text = Default::default();
            self.history.active = None;
            self.images.sources = vec![pic];
            if self.tool.is_none() {
                self.tool = Some(Tool::Text)
            }
            self.place(true);
            self.begin();
        }
    }
    pub fn copy_result(&mut self) {
        self.copy_string(&self.result());
        self.copied = self.status == L::Copied.t();
    }
    fn copy_string(&mut self, s: &str) {
        if s.is_empty() {
            self.notify(L::NoText.t());
            return;
        }
        #[cfg(test)]
        let copy = super::validation::copy_test;
        #[cfg(not(test))]
        let copy = output::copy_text_to_clipboard;
        let ok = copy(&s.replace("\r\n", "\n").replace('\n', "\r\n")).is_ok();
        self.notify(if ok { L::Copied } else { L::ClipboardFail }.t());
    }
    fn save_image(&mut self) {
        let Some(path) = filedlg::pick_save_file(self.hwnd, None, "AirSnip.png", "png") else {
            return;
        };
        let ok = self
            .output_photo()
            .is_some_and(|p| output::save_file(&p, &path).is_ok());
        self.notify(if ok { L::Saved } else { L::Failed }.t());
    }
    fn save_text(&mut self) {
        let ext = match self.tool {
            Some(Tool::Formula) => "tex",
            Some(Tool::Table) => ["tsv", "csv", "md", "tex"][self.table.format],
            _ => "txt",
        };
        let Some(path) = filedlg::document(self.hwnd, ext) else {
            return;
        };
        let mut text = self.result();
        if matches!(ext, "csv" | "tsv") {
            text.insert(0, '\u{feff}');
        }
        self.notify(
            if std::fs::write(path, text).is_ok() {
                L::Saved
            } else {
                L::Failed
            }
            .t(),
        );
    }
    fn excel(&mut self) {
        let Some(path) = filedlg::document(self.hwnd, "xlsx") else {
            return;
        };
        let rows = self.table.rows.clone();
        self.launch(Job::Excel, move || {
            let r = backend::request(json!({"op":"xlsx","rows":rows}), &[])?;
            std::fs::write(path, &r.blob).map_err(|_| L::Failed.t().to_owned())?;
            Ok(r)
        })
    }
    pub fn first_link(&self) -> Option<String> {
        let text = self.focused_text();
        let value = if text.is_empty() { self.out.text() } else { text };
        value
            .split_whitespace()
            .map(|s| s.trim_matches(['(', ')', '<', '>', ',', '。', '，', '（', '）', '；']))
            .find(|s| web_url(s))
            .map(str::to_string)
    }
    pub fn follow(&self, s: &str) {
        if web_url(s) && confirm(self.hwnd, &format!("{}\n\n{s}", L::UrlConfirm.t())) {
            app::open::url(s);
        }
    }
    fn search(&mut self) {
        let s = self.focused_text();
        if s.trim().is_empty() {
            self.notify(L::NoSelection.t());
            return;
        }
        if confirm(self.hwnd, &format!("{}\n\n{s}", L::SearchConfirm.t())) {
            let q = s.as_bytes().iter().map(|b| format!("%{b:02X}")).collect::<String>();
            app::open::url(&format!("https://www.bing.com/search?q={q}"));
        }
    }
}
fn web_url(s: &str) -> bool {
    (s.starts_with("https://") || s.starts_with("http://"))
        && !s
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\'))
}
#[cfg(test)]
mod tests {
    #[test]
    fn restrict_open() {
        assert!(super::web_url("https://example.com/path"));
        assert!(!super::web_url("file://local"));
        assert!(!super::web_url("https://a/a\nb"));
    }
}
