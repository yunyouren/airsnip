// SPDX-License-Identifier: GPL-3.0-only
//! 入口：初始化应用壳并进入消息循环。

// release 版为 GUI 子系统（双击不弹黑色控制台窗口）；debug 版保留控制台，
// 便于查看 `perf.rs` 的埋点输出。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod app;
pub mod capture;
pub mod diagnose;
pub mod editor;
pub mod i18n;
pub mod longshot;
mod models;
pub mod output;
pub mod overlay;
pub mod perf;
pub mod pin;
pub mod render;
pub mod settings;
mod studio;
pub mod theme;
pub mod update;

fn main() {
    use app::autostart::{AutostartState, query, set_autostart};
    match std::env::args().nth(1).as_deref() {
        Some("--enable-autostart") => {
            std::process::exit(i32::from(!set_autostart(true).shows_enabled()));
        }
        Some("--remove-autostart") => {
            if matches!(query(), AutostartState::Ok) {
                set_autostart(false);
            }
            return;
        }
        _ => {}
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--history")) {
        studio::history_entry();
        return;
    }
    std::process::exit(app::run());
}
