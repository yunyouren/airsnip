// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14/15, PIN-7, SYS-10. Native result windows on their own event loops.
mod actions;
mod archive;
mod backend;
mod card;
mod compare;
mod controls;
mod draw;
mod grid;
mod image;
mod layout;
mod menu;
mod paint;
mod style;
mod tasks;
#[cfg(test)]
mod validation;
mod visual;
mod window;

use crate::{
    app::{self, popmenu},
    i18n::studio::L,
    render::icon::Icon,
    settings::{
        Config,
        recognition::{Recognition, Tool},
    },
    theme::Palette,
};
use card::Card;
use std::sync::{Arc, Mutex};
use tiny_skia::Pixmap;
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    UI::WindowsAndMessaging::*,
};
type Anchor = (i32, i32, i32, i32);
type Photo = Arc<Pixmap>;

struct Request {
    tool: Tool,
    image: Photo,
    anchor: Anchor,
}
static PENDING: Mutex<Option<Request>> = Mutex::new(None);

impl Tool {
    pub(crate) fn icon(self) -> Icon {
        match self {
            Self::Text => Icon::Scan,
            Self::Translate => Icon::Translate,
            Self::Table => Icon::Grid,
            Self::Formula => Icon::Formula,
            Self::Code => Icon::Qr,
            Self::Image => Icon::Picture,
            Self::Combine => Icon::Combine,
            Self::Compare => Icon::Compare,
            Self::Visual => Icon::Search,
        }
    }
    fn photo(self) -> bool {
        matches!(self, Self::Image | Self::Combine | Self::Compare | Self::Visual)
    }
}

pub(crate) fn choose_tool(owner: HWND, p: &'static Palette, button: RECT) -> Option<Tool> {
    let mut last = None;
    let items = Recognition::load()
        .visible()
        .map(|tool| {
            let separator = last.is_some_and(|prev| prev != tool.photo());
            last = Some(tool.photo());
            popmenu::Item {
                id: tool as usize,
                icon: Some(tool.icon()),
                text: tool.label().t(),
                separator_before: separator,
            }
        })
        .collect();
    let id = popmenu::anchored(owner, items, p, Some(button))?;
    Tool::ALL.get(id).copied()
}

pub(crate) fn queue(tool: Tool, image: Pixmap, anchor: Anchor) {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Request {
        tool,
        image: Arc::new(image),
        anchor,
    });
}
pub(crate) fn after_capture() {
    if let Some(req) = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        start(Some(req));
    }
}
pub(crate) fn open(tool: Tool, image: Pixmap, anchor: Anchor) {
    start(Some(Request {
        tool,
        image: Arc::new(image),
        anchor,
    }));
}
pub(crate) fn open_history() {
    start(None)
}
pub(crate) fn history_entry() {
    if let Some(hwnd) = app::main_window() {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(app::IDM_HISTORY), LPARAM(0));
        }
    } else {
        std::process::exit(app::run());
    }
}

pub(crate) fn history(image: &Pixmap) {
    let opts = Recognition::load();
    if opts.history {
        backend::record(Arc::new(image.clone()), String::new(), &opts);
    }
}
fn start(req: Option<Request>) {
    std::thread::spawn(move || {
        if let Some(item) = &req
            && item.tool == Tool::Text
        {
            let opts = Recognition::load();
            if !opts.popup {
                match backend::ocr(&item.image, &opts) {
                    Ok(data) => {
                        if opts.history {
                            backend::record(item.image.clone(), data.text.clone(), &opts);
                        }
                        if crate::output::copy_text_to_clipboard(&data.text.replace('\n', "\r\n")).is_err() {
                            app::message_box(app::main_window(), L::ClipboardFail.t(), MB_OK | MB_ICONWARNING);
                        }
                    }
                    Err(e) => app::message_box(app::main_window(), &e, MB_OK | MB_ICONWARNING),
                }
                return;
            }
        }
        window::run(req);
    });
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> crate::overlay::geometry::SelRect {
    crate::overlay::geometry::SelRect {
        x,
        y,
        w: w.max(1),
        h: h.max(1),
    }
}
fn native_anchor(hwnd: HWND, b: crate::overlay::geometry::SelRect) -> RECT {
    let mut pos = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut pos);
    }
    let x = pos.left + b.x;
    let y = pos.top + b.y;
    RECT {
        left: x,
        top: y,
        right: x + b.w,
        bottom: y + b.h,
    }
}
fn confirm(hwnd: HWND, text: &str) -> bool {
    use windows::core::{HSTRING, w};
    unsafe {
        MessageBoxW(
            Some(hwnd),
            &HSTRING::from(text),
            w!("AirSnip"),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
}
