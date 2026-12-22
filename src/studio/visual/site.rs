// SPDX-License-Identifier: GPL-3.0-only
//! OCR-16. Custom provider, independent of the tray configuration.
use super::*;
use crate::{
    overlay::geometry::SelRect as R,
    studio::{card::Act, draw::Brush},
};
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Mode {
    #[default]
    Paste,
    File,
    Base64,
}
impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::Paste => L::SitePaste.t(),
            Self::File => L::SiteFile.t(),
            Self::Base64 => "Base64",
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Site {
    pub(super) custom: bool,
    pub(super) url: String,
    pub(super) field: String,
    pub(super) mode: Mode,
    #[serde(skip)]
    pub(crate) editing: bool,
}
impl Site {
    pub(super) fn bing() -> Self {
        Self {
            url: TARGET.into(),
            field: "imageBin".into(),
            mode: Mode::Base64,
            ..Default::default()
        }
    }
    pub(crate) fn paste(&self) -> bool {
        self.custom && self.mode == Mode::Paste
    }
    pub(crate) fn caption(&self) -> &'static str {
        if self.editing {
            self.mode.label()
        } else if self.custom {
            L::CustomSite.t()
        } else {
            "Bing"
        }
    }
    fn path() -> std::path::PathBuf {
        Config::config_dir().join("visual-search.json")
    }
    pub(crate) fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|v| serde_json::from_slice::<Self>(&v).ok())
            .filter(Self::valid)
            .unwrap_or_default()
    }
    fn store(&self) -> bool {
        let path = Self::path();
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        static WRITE: Mutex<()> = Mutex::new(());
        let _guard = WRITE.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(Config::config_dir())
            .and_then(|_| std::fs::write(&tmp, serde_json::to_vec(self)?))
            .and_then(|_| std::fs::rename(&tmp, path))
            .is_ok()
    }
    pub(super) fn valid(&self) -> bool {
        let Some(rest) = self.url.strip_prefix("https://") else {
            return false;
        };
        if self.url.len() > 2048
            || self.url.chars().any(|c| {
                c.is_control()
                    || c.is_whitespace()
                    || matches!(c,'\\'|'"'|'\''|'<'|'>'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return false;
        }
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = if let Some((name, port)) = authority.split_once(':') {
            if !matches!(port.parse::<u16>(), Ok(1..)) {
                return false;
            }
            name
        } else {
            authority
        };
        if host.len() > 253
            || !host.split('.').all(|part| {
                !part.is_empty()
                    && part.len() <= 63
                    && !part.starts_with('-')
                    && !part.ends_with('-')
                    && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return false;
        }
        self.mode == Mode::Paste
            || (!self.field.is_empty()
                && self.field.len() <= 80
                && self
                    .field
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-[]".contains(&b)))
    }
}
impl Card {
    pub fn site_menu(&mut self) {
        self.status.clear();
        if self.visual.editing {
            let modes = [Mode::Paste, Mode::File, Mode::Base64];
            let entries = modes
                .iter()
                .map(|&m| (m.label(), (self.visual.mode == m).then_some(Icon::Check), false))
                .collect();
            if let Some(i) = self.popup(Act::Format, entries) {
                self.visual.mode = modes[i];
            }
            return;
        }
        let mut entries = vec![("Bing", (!self.visual.custom).then_some(Icon::Check), false)];
        if self.visual.valid() {
            entries.push((L::CustomSite.t(), self.visual.custom.then_some(Icon::Check), false));
        }
        entries.push((L::EditSite.t(), Some(Icon::More), true));
        let edit = entries.len() - 1;
        let Some(i) = self.popup(Act::Format, entries) else {
            return;
        };
        if i == edit {
            self.visual.editing = true;
            self.source.set(if self.visual.url.is_empty() {
                "https://"
            } else {
                &self.visual.url
            });
            self.out.set(if self.visual.field.is_empty() {
                "image"
            } else {
                &self.visual.field
            });
            self.arrange();
            self.source.select();
        } else if self.visual.valid() {
            let mut site = self.visual.clone();
            site.custom = i == 1;
            if site.store() {
                self.visual = site
            } else {
                self.notify(L::Failed.t())
            }
        }
    }
    pub fn save_site(&mut self) {
        let site = Site {
            editing: false,
            custom: true,
            url: self.source.text().trim().into(),
            field: self.out.text().trim().into(),
            mode: self.visual.mode,
        };
        if !site.valid() {
            self.notify(L::BadSite.t());
            return;
        }
        if !site.store() {
            self.notify(L::Failed.t());
            return;
        }
        self.finish_site();
        self.notify(L::Saved.t());
    }
    pub fn finish_site(&mut self) {
        self.source.set("");
        self.out.set("");
        self.status.clear();
        self.visual = Site::load();
    }
    pub fn site_rects(&self) -> (R, Option<R>) {
        let r = self.body();
        let pad = self.px(8);
        let h = (r.h - self.px(110)).clamp(self.px(35), self.px(92));
        let url = rect(r.x + pad, r.y + self.px(34), r.w - 2 * pad, h);
        let field = rect(url.x, url.y + h + self.px(44), url.w, self.px(28));
        (url, (self.visual.mode != Mode::Paste).then_some(field))
    }
    pub fn draw_site(&self, b: &mut Brush) {
        let (url, field) = self.site_rects();
        let r = self.body();
        for (area, name) in [(Some(url), L::SiteUrl), (field, L::SiteField)] {
            if let Some(a) = area {
                b.text(
                    rect(r.x, a.y - self.px(33), r.w, self.px(25)),
                    name.t(),
                    self.p.text,
                    false,
                    false,
                );
                b.fill(rect(r.x, a.y - self.px(4), r.w, a.h + self.px(8)), 5, self.p.border);
                b.fill(
                    rect(r.x + 1, a.y - self.px(4) + 1, r.w - 2, a.h + self.px(8) - 2),
                    5,
                    self.p.bg,
                );
            }
        }
        if field.is_none() {
            b.text(
                rect(r.x, url.y + url.h + self.px(14), r.w, self.px(30)),
                L::PasteHint.t(),
                self.p.text_dim,
                false,
                false,
            )
        }
    }
    pub fn draw_visual_preview(&mut self, b: &mut Brush, r: R) {
        let canvas = rect(r.x, r.y, r.w, r.h - b.px(31));
        b.fill(canvas, 6, b.p.row_hover);
        if let Some(pic) = self.images.current() {
            b.picture(canvas, &pic, false);
        }
        self.images.area = None;
        let note = if self.visual.custom {
            format!(
                "{} · {}",
                self.visual
                    .url
                    .trim_start_matches("https://")
                    .split(['/', '?', '#'])
                    .next()
                    .unwrap_or_default(),
                self.visual.mode.label()
            )
        } else {
            L::VisualHint.t().to_string()
        };
        b.text(
            rect(r.x, canvas.y + canvas.h + b.px(2), r.w, b.px(29)),
            &note,
            b.p.text_dim,
            false,
            false,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_destinations() {
        let mut s = Site::bing();
        assert!(s.valid());
        for bad in [
            "https://",
            "http://example.org",
            "https://user@x.test",
            "https://a.test/\"><img",
            "https://a.test\\evil",
            "https://x.test:99999",
            "javascript:alert(1)",
        ] {
            s.url = bad.into();
            assert!(!s.valid());
        }
        s.url = "https://example.org:8443/query?a=1&b=2".into();
        assert!(s.valid());
        s.field = "a' onclick".into();
        assert!(!s.valid());
        s.mode = Mode::Paste;
        assert!(s.valid());
    }
}
