// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14/15. Manual Windows UI harness. No hotkeys, clipboard writes or automatic history.
use super::*;
use crate::{
    i18n::{Lang, set_current},
    settings::{ThemeSetting, UiScale},
};

#[test]
#[ignore = "Interactive result card in an isolated test profile. Close the card to finish."]
fn native_window() {
    let arg = |s| std::env::var(s).unwrap_or_default();
    let mut c = Config::load();
    c.recognition.copy = arg("AIRSNIP_MOCK_COPY") == "1";
    c.recognition.history = false;
    c.recognition.dismiss = arg("AIRSNIP_DISMISS") == "1";
    c.theme = if arg("AIRSNIP_THEME") == "dark" {
        ThemeSetting::Dark
    } else {
        ThemeSetting::Light
    };
    c.ui_scale = match arg("AIRSNIP_SCALE").as_str() {
        "100" => UiScale::P100,
        "150" => UiScale::P150,
        _ => UiScale::P125,
    };
    set_current(match arg("AIRSNIP_LANGUAGE").as_str() {
        "en" => Lang::En,
        "ja" => Lang::Ja,
        "zh-TW" => Lang::ZhHant,
        _ => Lang::ZhHans,
    });
    let name = arg("AIRSNIP_TOOL");
    let req = if name == "History" {
        None
    } else {
        let tool = Tool::ALL
            .into_iter()
            .find(|t| format!("{t:?}") == name)
            .unwrap_or(Tool::Text);
        let pic = Pixmap::load_png(arg("AIRSNIP_BENCH")).unwrap();
        Some(Request {
            tool,
            image: Arc::new(pic),
            anchor: (140, 130, 40, 20),
        })
    };
    window::open_window(req, c).unwrap();
    crate::overlay::shutdown_ocr();
}

pub(super) fn fixtures(c: &mut Card) {
    if let Some(file) = std::env::var_os("AIRSNIP_EXTRA_IMAGE") {
        c.images.sources.push(Arc::new(Pixmap::load_png(file).unwrap()));
    }
}
pub(super) fn copy_test(s: &str) -> Result<(), String> {
    // Validation windows never overwrite a real user's clipboard.
    if !s.trim().is_empty() {
        println!("copy {} UTF16 code units", s.encode_utf16().count());
        Ok(())
    } else {
        Err("empty".into())
    }
}
