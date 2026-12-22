// SPDX-License-Identifier: GPL-3.0-only
//! OCR-15. One task per card. Only busy cards wake up to collect results.
use super::{
    backend::Response,
    window::{POLL, PREVIEW},
    *,
};
use serde_json::json;
use std::sync::mpsc::{self, Receiver, TryRecvError};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Job {
    Ocr,
    Translate,
    Tex,
    Preview(u64),
    Table,
    Barcode,
    Compose,
    Archive(&'static str, i64),
    Excel,
    Visual,
}
pub(super) struct Pending {
    pub job: Job,
    recv: Receiver<Result<Response, String>>,
}
impl Card {
    pub fn busy(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| !matches!(p.job, Job::Preview(_)))
    }
    pub fn launch<F>(&mut self, job: Job, task: F)
    where
        F: FnOnce() -> Result<Response, String> + Send + 'static,
    {
        if self.pending.is_some() {
            return;
        }
        let (tx, recv) = mpsc::channel();
        self.pending = Some(Pending { job, recv });
        self.copied = false;
        self.status.clear();
        self.problem.clear();
        if self.busy() {
            self.out.readonly(true);
            self.source.readonly(true);
        }
        std::thread::spawn(move || {
            let _ = tx.send(task());
        });
        unsafe {
            SetTimer(Some(self.hwnd), POLL, 40, None);
        }
        self.arrange();
    }
    pub fn begin(&mut self) {
        let Some(tool) = self.tool else {
            self.archive("list", 0);
            return;
        };
        let Some(im) = self.images.sources.first().cloned() else {
            return;
        };
        match tool {
            Tool::Visual => {
                self.visual = visual::Site::load();
                self.arrange();
            }
            Tool::Formula => self.launch(Job::Tex, move || backend::request(json!({"op":"formula"}), &[im])),
            Tool::Code => self.launch(Job::Barcode, move || backend::request(json!({"op":"qr"}), &[im])),
            Tool::Combine if self.images.multi() => self.compose(),
            t if t.photo() => {
                self.images.split = 0.5;
                self.arrange();
            }
            _ => {
                if !self.text.smart.is_empty() {
                    self.recognized(false);
                    return;
                }
                let opts = self.opts.clone();
                self.launch(Job::Ocr, move || {
                    let v = backend::ocr(&im, &opts)?;
                    Ok(Response {
                        meta: json!({"text":v.text,"raw":v.raw,"smart":v.smart,"blocks":v.blocks}),
                        blob: vec![],
                    })
                })
            }
        }
    }
    fn recognized(&mut self, fresh: bool) {
        let s = &self.text.text;
        match self.tool {
            Some(Tool::Translate) => {
                self.source.set(s);
                self.to_zh = direction(self.opts.direction, s);
                self.translate()
            }
            Some(Tool::Table) => {
                let blocks = self.text.blocks.clone();
                if blocks.is_array() {
                    self.launch(Job::Table, move || {
                        backend::request(json!({"op":"table","blocks":blocks}), &[])
                    })
                } else {
                    self.problem = L::NoData.t().to_owned();
                }
            }
            _ => {
                self.out.set(s);
                if !fresh {
                    self.arrange();
                    self.place(false);
                }
                if fresh && self.opts.copy {
                    self.copy_result()
                }
                if fresh {
                    self.remember()
                }
            }
        }
    }
    pub fn translate(&mut self) {
        let input = self.source.text();
        let to_zh = self.to_zh;
        if input.trim().is_empty() {
            self.stale = true;
            self.notify(L::NoText.t());
            return;
        }
        self.launch(Job::Translate, move || {
            backend::request(json!({"op":"translate","text":input,"to_zh":to_zh}), &[])
        })
    }
    fn remember(&self) {
        if self.opts.history
            && let Some(im) = self.images.sources.first()
        {
            backend::record(im.clone(), self.result(), &self.opts);
        }
    }
    pub fn changed(&mut self, control: HWND) {
        if self.visual.editing {
            self.status.clear();
            self.refresh();
            return;
        }
        if self.list() {
            self.history.query = self.source.text();
            self.history.top = 0;
            self.refresh();
            return;
        }
        self.dirty = true;
        self.copied = false;
        if self.tool == Some(Tool::Translate) && control == self.source.hwnd {
            self.stale = true;
        }
        self.status.clear();
        if self.tool == Some(Tool::Formula) && control == self.out.hwnd {
            self.math = None;
            self.revision += 1;
            unsafe {
                SetTimer(Some(self.hwnd), PREVIEW, 460, None);
            }
        }
        self.refresh();
    }
    pub fn preview_tex(&mut self) {
        if self.tool != Some(Tool::Formula) {
            return;
        }
        self.preview_due = self.pending.is_some();
        let tex = self.out.text();
        if !self.preview_due && !tex.trim().is_empty() {
            self.launch(Job::Preview(self.revision), move || {
                backend::request(json!({"op":"preview","text":tex}), &[])
            })
        }
    }
    pub fn poll(&mut self) {
        let Some(p) = self.pending.as_ref() else { return };
        let response = match p.recv.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(L::ActionError.t().to_owned()),
            Ok(result) => result,
        };
        let job = p.job;
        self.pending = None;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), POLL);
        }
        self.out.readonly(false);
        self.source.readonly(false);
        if let Err(e) = response.and_then(|r| self.received(job, r)) {
            match job {
                Job::Preview(_) => self.math = None,
                Job::Visual
                | Job::Compose
                | Job::Excel
                | Job::Archive("add" | "edit" | "remove" | "star" | "clear", _) => self.notify(&e),
                Job::Translate if !self.source.text().is_empty() => {
                    self.stale = true;
                    self.notify(&e)
                }
                _ => self.problem = e,
            }
        }
        if self.preview_due && self.pending.is_none() {
            self.preview_tex()
        }
        self.arrange();
        if matches!(job, Job::Ocr | Job::Translate | Job::Barcode | Job::Tex | Job::Table) && !self.busy() {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), super::window::FIT, WPARAM(0), LPARAM(0));
            }
        }
    }
    fn received(&mut self, job: Job, r: Response) -> Result<(), String> {
        match job {
            Job::Ocr => {
                self.text = backend::TextResult {
                    text: r.text(),
                    raw: r.meta["raw"].as_str().unwrap_or("").to_owned(),
                    smart: r.meta["smart"].as_str().unwrap_or("").to_owned(),
                    blocks: r.meta["blocks"].clone(),
                };
                self.recognized(true);
            }
            Job::Translate => {
                self.stale = false;
                self.out.set(&r.text());
                self.remember()
            }
            Job::Barcode | Job::Tex => {
                if r.text().is_empty() {
                    return Err(if job == Job::Barcode { L::NoCode } else { L::CropFormula }.t().into());
                }
                self.out.set(&r.text());
                self.math = r.picture();
                self.remember();
            }
            Job::Table => {
                let rows: Vec<Vec<String>> = serde_json::from_value(r.meta["rows"].clone()).unwrap_or_default();
                if rows.is_empty() || rows[0].is_empty() {
                    return Err(L::NoData.t().into());
                }
                self.table.rows = rows;
                self.remember();
            }
            Job::Preview(n) => {
                if n == self.revision {
                    self.math = r.picture()
                }
            }
            Job::Compose => self.images.output = Some(r.picture().ok_or_else(|| L::Failed.t().to_owned())?),
            Job::Archive(op, id) => self.archived(op, id, r)?,
            Job::Excel => self.notify(L::Saved.t()),
            Job::Visual => {}
        }
        Ok(())
    }
}
pub(super) fn direction(pref: usize, s: &str) -> bool {
    match pref {
        1 => true,
        2 => false,
        _ => {
            let latin = s
                .split_whitespace()
                .filter(|word| !word.contains("://"))
                .flat_map(str::chars)
                .filter(char::is_ascii_alphabetic)
                .count();
            let han = s.chars().filter(|&c| ('\u{3400}'..='\u{9fff}').contains(&c)).count();
            han == 0 || latin > han * 3
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn automatic_direction() {
        assert!(super::direction(0, "recognize text"));
        assert!(!super::direction(0, "本地 OCR 测试"));
        assert!(!super::direction(0, "中文 https://example.com/very-long-url"));
        assert!(super::direction(1, "中文"));
        assert!(!super::direction(2, "English"));
    }
}
