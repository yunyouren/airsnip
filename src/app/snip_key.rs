// SPDX-License-Identifier: GPL-3.0-only
//! Only while Windows owns Win+Shift+S. The hook runs on the tray thread.
use std::cell::Cell;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT},
        WindowsAndMessaging::{
            CallNextHookEx, HHOOK, KBDLLHOOKSTRUCT, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
            WH_KEYBOARD_LL, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
        },
    },
};

thread_local! {
    static ACTIVE: Cell<Option<(HHOOK,HWND)>> = const { Cell::new(None) };
    static PRESSED: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn install(hwnd: HWND) -> bool {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return false;
        };
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(callback), Some(module.into()), 0) else {
            return false;
        };
        ACTIVE.set(Some((hook, hwnd)));
    }
    true
}

pub(super) fn remove() {
    if let Some((hook, _)) = ACTIVE.take() {
        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
    }
    PRESSED.set(false);
}

unsafe extern "system" fn callback(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: HC_ACTION supplies a keyboard event valid until this callback returns.
    unsafe {
        if code == 0
            && (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode == 0x53
            && let Some((_, hwnd)) = ACTIVE.get()
        {
            match w.0 as u32 {
                WM_KEYUP | WM_SYSKEYUP if PRESSED.replace(false) => return LRESULT(1),
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    if PRESSED.get() {
                        return LRESULT(1);
                    }
                    let down = |key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| {
                        GetAsyncKeyState(key.0 as i32) < 0
                    };
                    if (down(VK_LWIN) || down(VK_RWIN))
                        && down(VK_SHIFT)
                        && !down(VK_CONTROL)
                        && !down(VK_MENU)
                        && PostMessageW(Some(hwnd), WM_HOTKEY, WPARAM(super::ID_HOTKEY_SHOT as usize), LPARAM(0))
                            .is_ok()
                    {
                        PRESSED.set(true);
                        return LRESULT(1);
                    }
                }
                _ => {}
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
