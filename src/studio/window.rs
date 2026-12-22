// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. Each window has an independent event loop. Modal dialogs may reenter the parent.
use super::{card::Act, *};
use crate::overlay::ui::Ui;
use std::{cell::RefCell, sync::Once};
use windows::{
    Win32::{
        Foundation::{LRESULT, POINT},
        System::LibraryLoader::{GetModuleHandleW, LoadLibraryW},
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*},
    },
    core::w,
};
thread_local! {static CURRENT:RefCell<Option<Card>>=const{RefCell::new(None)};}
pub(super) const POLL: usize = 101;
pub(super) const NOTICE: usize = 102;
pub(super) const PREVIEW: usize = 103;
const LEAVE: u32 = WM_APP + 27;
pub(super) const FIT: u32 = WM_APP + 28;
static INIT: Once = Once::new();

pub(super) fn run(req: Option<Request>) {
    let cfg = Config::load();
    if open_window(req, cfg).is_none() {
        app::message_box(app::main_window(), L::ActionError.t(), MB_ICONWARNING | MB_OK);
    }
}
pub(super) fn open_window(req: Option<Request>, cfg: Config) -> Option<()> {
    let scale = Ui::resolve(cfg.ui_scale).scale();
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None).ok()?.into();
        let class = w!("airsnip.result");
        INIT.call_once(|| {
            let _ = LoadLibraryW(w!("Msftedit.dll"));
            RegisterClassW(&WNDCLASSW {
                style: CS_DROPSHADOW,
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class,
                ..Default::default()
            });
        });
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            w!("AirSnip"),
            WS_POPUP | WS_CLIPCHILDREN,
            pt.x,
            pt.y,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )
        .ok()?
    };
    let Some(mut c) = Card::new(hwnd, req, cfg, scale) else {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return None;
    };
    #[cfg(test)]
    super::validation::fixtures(&mut c);
    c.place(true);
    c.begin();
    CURRENT.set(Some(c));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_KEYDOWN
                && CURRENT.with_borrow_mut(|v| v.as_mut().is_some_and(|c| c.key(msg.wParam.0 as u32)))
            {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    CURRENT.set(None);
    Some(())
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        unsafe {
            PostQuitMessage(0);
        }
        return LRESULT(0);
    }
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    let answer = CURRENT.with(|v| v.try_borrow_mut().ok()?.as_mut()?.handle(msg, w, l));
    answer
        .map(LRESULT)
        .unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, w, l) })
}
fn xy(v: LPARAM) -> (i32, i32) {
    (v.0 as i16 as i32, (v.0 >> 16) as i16 as i32)
}
impl Card {
    fn key(&mut self, key: u32) -> bool {
        if self.visual.editing {
            match key {
                0x1b => self.dispatch(Act::CancelSite),
                13 => self.dispatch(Act::Upload),
                _ => return false,
            }
            return true;
        }
        match key {
            0x1b if self.table.editing.is_some() => {
                self.table.finish(&mut self.out, false);
                self.refresh();
            }
            0x1b => self.dispatch(Act::Close),
            9 | 13 if self.table.editing.is_some() => self.next_cell(key == 13),
            13 if self.list() => {
                if let Some(Act::Entry(id)) = self
                    .title_hits
                    .iter()
                    .map(|it| it.1)
                    .find(|a| matches!(a, Act::Entry(_)))
                {
                    self.dispatch(Act::Entry(id))
                }
            }
            0x56 if unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 && self.photo() => {
                self.dispatch(if matches!(self.tool, Some(Tool::Combine | Tool::Compare)) {
                    Act::AddClip
                } else {
                    Act::Paste
                })
            }
            _ => return false,
        }
        true
    }
    fn nc(&self, l: LPARAM) -> isize {
        let mut pos = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut pos);
        }
        let (x, y) = xy(l);
        let (x, y) = (x - pos.left, y - pos.top);
        let pad = self.px(5);
        let corner = self.px(11);
        let zone = if x >= self.w - corner && y >= self.h - corner {
            HTBOTTOMRIGHT
        } else if x < corner && y >= self.h - corner {
            HTBOTTOMLEFT
        } else if x < corner && y < corner {
            HTTOPLEFT
        } else if x >= self.w - corner && y < corner {
            HTTOPRIGHT
        } else if y < pad {
            HTTOP
        } else if y >= self.h - pad {
            HTBOTTOM
        } else if x < pad {
            HTLEFT
        } else if x >= self.w - pad {
            HTRIGHT
        } else if y < self.px(44) && self.hit(x, y).is_none() {
            HTCAPTION
        } else {
            HTCLIENT
        };
        zone as isize
    }
    fn handle(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        let (x, y) = xy(l);
        match msg {
            WM_NCHITTEST => return Some(self.nc(l)),
            WM_GETMINMAXINFO => {
                let mm = unsafe { &mut *(l.0 as *mut MINMAXINFO) };
                mm.ptMinTrackSize = POINT {
                    x: self.px(362),
                    y: self.px(
                        if self.list()
                            || self.photo()
                            || matches!(self.tool, Some(Tool::Translate | Tool::Table | Tool::Formula))
                        {
                            264
                        } else {
                            154
                        },
                    ),
                };
            }
            WM_ENTERSIZEMOVE => {
                self.anchor = None;
                self.manual_size = true;
            }
            WM_SIZE if x > 0 && y > 0 => {
                self.w = x;
                self.h = y;
                self.table.finish(&mut self.out, true);
                self.rounded();
                self.arrange();
            }
            WM_DPICHANGED => {
                self.arrange();
            }
            FIT => self.place(false),
            WM_PAINT => self.paint(),
            WM_LBUTTONDOWN => match self.hit(x, y) {
                Some(Act::Canvas) => self.canvas_down(x, y),
                Some(a) => self.dispatch(a),
                None => {
                    self.table.finish(&mut self.out, true);
                    self.refresh();
                }
            },
            WM_LBUTTONUP => self.canvas_up(x, y),
            WM_CAPTURECHANGED => self.images.drag = None,
            WM_MOUSEMOVE => {
                if self.images.drag.is_some() {
                    self.canvas_move(x, y);
                    return Some(0);
                }
                let hit = self.hit(x, y);
                if hit != self.hover {
                    self.hover = hit;
                    self.refresh();
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut track);
                    }
                }
            }
            WM_MOUSELEAVE => {
                self.hover = None;
                self.refresh();
            }
            WM_MOUSEWHEEL if self.list() || self.tool == Some(Tool::Table) => {
                self.dispatch(if (w.0 >> 16) as i16 > 0 {
                    Act::Previous
                } else {
                    Act::Next
                });
            }
            WM_COMMAND if (w.0 >> 16) as u32 == EN_CHANGE => self.changed(HWND(l.0 as *mut _)),
            WM_NOTIFY => {
                if !self.visual.editing
                    && let Some(s) = controls::link(l)
                {
                    self.follow(&s)
                }
            }
            WM_TIMER => match w.0 {
                POLL => self.poll(),
                NOTICE => {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), NOTICE);
                    }
                    self.status.clear();
                    self.copied = false;
                    self.refresh();
                }
                PREVIEW => {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), PREVIEW);
                    }
                    self.preview_tex();
                }
                _ => {}
            },
            WM_ACTIVATE if w.0 as u16 == 0 && self.can_dismiss() => unsafe {
                let _ = PostMessageW(Some(self.hwnd), LEAVE, WPARAM(0), LPARAM(0));
            },
            LEAVE if self.can_dismiss() && unsafe { GetForegroundWindow() } != self.hwnd => self.dispatch(Act::Close),
            WM_CLOSE => {
                if self.history.active.is_some() && self.dirty && !confirm(self.hwnd, L::Discard.t()) {
                    return Some(0);
                }
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
            }
            _ => return None,
        }
        Some(0)
    }
}
