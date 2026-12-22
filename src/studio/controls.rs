// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14. Plain text RichEdit for native IME, selection, undo and detected links.
use super::*;
use crate::overlay::geometry::SelRect;
use windows::{
    Win32::{
        Foundation::COLORREF,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::Controls::{EM_GETLINECOUNT, EM_GETSEL, EM_SETREADONLY, EM_SETSEL, RichEdit::*},
        UI::Input::KeyboardAndMouse::SetFocus,
    },
    core::{HSTRING, PWSTR, w},
};

pub(super) const BODY: f32 = 17.;
pub(super) const LABEL: f32 = 15.;
pub(super) const TITLE: f32 = 16.;

pub(super) struct Edit {
    pub hwnd: HWND,
    font: HFONT,
    position: Option<SelRect>,
}
fn rgb(c: [u8; 4]) -> u32 {
    u32::from_le_bytes([c[0], c[1], c[2], 0])
}
impl Edit {
    pub fn create(parent: HWND, scale: f32, p: &Palette) -> Option<Self> {
        let mut font = LOGFONTW {
            lfHeight: -(BODY * scale).round() as i32,
            lfCharSet: DEFAULT_CHARSET,
            lfQuality: CLEARTYPE_QUALITY,
            ..Default::default()
        };
        let family = crate::render::text::FontSpec::new(BODY).family;
        for (out, c) in font.lfFaceName.iter_mut().take(31).zip(family.encode_utf16()) {
            *out = c;
        }
        let style =
            WS_CHILD | WS_VSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32);
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("RICHEDIT50W"),
                w!(""),
                style,
                0,
                0,
                10,
                10,
                Some(parent),
                None,
                Some(GetModuleHandleW(None).ok()?.into()),
                None,
            )
        }
        .ok()?;
        let edit = Self {
            hwnd,
            font: unsafe { CreateFontIndirectW(&font) },
            position: None,
        };
        edit.send(EM_SETTEXTMODE, TM_PLAINTEXT.0 as usize, 0);
        edit.send(WM_SETFONT, edit.font.0 as usize, 1);
        edit.send(EM_SETBKGNDCOLOR, 0, rgb(p.bg) as isize);
        let fmt = CHARFORMATW {
            cbSize: size_of::<CHARFORMATW>() as u32,
            dwMask: CFM_COLOR,
            crTextColor: COLORREF(rgb(p.text)),
            ..Default::default()
        };
        edit.send(EM_SETCHARFORMAT, SCF_ALL as usize, &fmt as *const _ as isize);
        edit.send(EM_AUTOURLDETECT, 1, 0);
        edit.send(EM_SETEVENTMASK, 0, (ENM_CHANGE | ENM_LINK) as isize);
        edit.send(EM_EXLIMITTEXT, 0, 2_000_000);
        Some(edit)
    }
    fn send(&self, msg: u32, w: usize, l: isize) -> isize {
        unsafe { SendMessageW(self.hwnd, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
    }
    pub fn place(&mut self, r: Option<SelRect>) {
        if self.position == r {
            return;
        }
        self.position = r;
        unsafe {
            if let Some(r) = r {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
                );
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
    pub fn readonly(&self, v: bool) {
        self.send(EM_SETREADONLY, v as usize, 0);
    }
    pub fn select(&self) {
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
        self.send(EM_SETSEL, 0, -1);
    }
    pub fn set(&self, text: &str) {
        unsafe {
            let _ = SetWindowTextW(
                self.hwnd,
                &HSTRING::from(text.replace("\r\n", "\n").replace('\n', "\r\n")),
            );
        }
        self.send(EM_SETSEL, 0, 0);
    }
    pub fn text(&self) -> String {
        let n = unsafe { GetWindowTextLengthW(self.hwnd) }.max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        let end = unsafe { GetWindowTextW(self.hwnd, &mut buf) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..end])
            .replace("\r\n", "\n")
            .replace('\r', "\n")
    }
    pub fn lines(&self) -> i32 {
        // RichEdit defers wrap calculations until it processes its first paint.
        unsafe {
            let _ = UpdateWindow(self.hwnd);
        }
        (self.send(EM_GETLINECOUNT, 0, 0) as i32).max(1)
    }
    pub fn selection(&self) -> String {
        let (mut a, mut b) = (0i32, 0i32);
        self.send(EM_GETSEL, &mut a as *mut _ as usize, &mut b as *mut _ as isize);
        range(self.hwnd, CHARRANGE { cpMin: a, cpMax: b })
    }
}
fn range(hwnd: HWND, chrg: CHARRANGE) -> String {
    let n = chrg.cpMax.saturating_sub(chrg.cpMin);
    if !(1..=2_000_000).contains(&n) {
        return String::new();
    }
    let mut buffer = vec![0u16; 2 * n as usize + 1];
    let mut tr = TEXTRANGEW {
        chrg,
        lpstrText: PWSTR(buffer.as_mut_ptr()),
    };
    let end = unsafe { SendMessageW(hwnd, EM_GETTEXTRANGE, None, Some(LPARAM(&mut tr as *mut _ as isize))).0 };
    String::from_utf16_lossy(&buffer[..(end.max(0) as usize).min(buffer.len())])
}
pub(super) fn link(l: LPARAM) -> Option<String> {
    if l.0 == 0 {
        return None;
    }
    // Only process EN_LINK after verifying the notification type.
    let nm = unsafe { (l.0 as *const windows::Win32::UI::Controls::NMHDR).read_unaligned() };
    if nm.code != EN_LINK {
        return None;
    }
    let event = unsafe { (l.0 as *const ENLINK).read_unaligned() };
    (event.msg == WM_LBUTTONUP).then(|| range(nm.hwndFrom, event.chrg))
}
impl Drop for Edit {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legible() {
        assert!(std::hint::black_box(BODY) >= 16. && TITLE >= 16. && LABEL >= 15.);
    }
}
