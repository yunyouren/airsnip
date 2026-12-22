// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14 / SYS-10. Reuse native settings toggles, menus and navigation.
use super::{
    Panel,
    controls::{Row, RowId as R, RowKind as Kind, Section},
};
use crate::render::icon::{self, Icon};
use crate::{i18n::studio::L, settings::recognition::Tool as MenuTool};
use tiny_skia::Pixmap;
use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_YESNO, MessageBoxW};
use windows::core::{HSTRING, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pref {
    Popup,
    Copy,
    Smart,
    Dismiss,
    History,
    Engine,
    Idle,
    Direction,
    Limit,
    Days,
    Open,
    Manage,
    Info,
    Tool(usize),
}
use Pref::*;
pub(super) fn rows(sec: Section) -> Vec<(R, Kind, &'static str)> {
    use Kind::*;
    let specs = match sec {
        Section::Recognition => vec![
            (Popup, Toggle, L::PrefPopup),
            (Copy, Toggle, L::PrefCopy),
            (Smart, Toggle, L::PrefSmart),
            (Dismiss, Toggle, L::PrefBlur),
            (Engine, Select, L::PrefModel),
            (Idle, Select, L::PrefIdle),
            (Direction, Select, L::PrefLanguage),
            (Manage, Button, L::PrefMenu),
        ],
        Section::Archive => vec![
            (History, Toggle, L::PrefHistory),
            (Limit, Select, L::PrefLimit),
            (Days, Select, L::PrefDays),
            (Open, Button, L::PrefFav),
            (Info, Readonly, L::PrefPrivacy),
        ],
        Section::RecognitionMenu => MenuTool::ALL
            .iter()
            .enumerate()
            .map(|(i, t)| (Pref::Tool(i), Toggle, t.label()))
            .collect(),
        _ => vec![],
    };
    specs
        .into_iter()
        .map(|(k, v, l)| (R::Recognition(k), v, l.t()))
        .collect()
}
pub(super) fn toggle(p: &Panel, k: Pref) -> bool {
    let c = &p.config.recognition;
    match k {
        Popup => c.popup,
        Copy => c.copy,
        Smart => c.smart,
        Dismiss => c.dismiss,
        History => c.history,
        Pref::Tool(i) => !c.hidden.contains(&c.order[i]),
        _ => false,
    }
}
pub(super) fn click(p: &mut Panel, k: Pref) {
    let c = &mut p.config.recognition;
    match k {
        Popup => {
            c.popup = !c.popup;
            if !c.popup {
                c.copy = true;
            }
        }
        Copy => {
            c.copy = !c.copy;
            if !c.copy {
                c.popup = true;
            }
        }
        Smart => c.smart = !c.smart,
        Dismiss => c.dismiss = !c.dismiss,
        History => c.history = !c.history,
        Manage => {
            p.section = Section::RecognitionMenu;
            p.hover = None;
            return;
        }
        Open => {
            crate::studio::open_history();
            return;
        }
        Pref::Tool(i) => {
            let item = c.order[i];
            if c.hidden.contains(&item) {
                c.hidden.retain(|t| *t != item)
            } else if c.hidden.len() + 1 < c.order.len() {
                c.hidden.push(item)
            }
        }
        _ => return,
    }
    p.config_dirty = true;
}
const IDLES: [u64; 5] = [0, 30, 60, 120, 300];
const DAYS: [usize; 5] = [1, 7, 30, 90, 0];
const LIMITS: [usize; 6] = [10, 20, 30, 50, 100, 500];
pub(super) fn choices(k: Pref) -> Vec<&'static str> {
    match k {
        Engine => vec![L::PrefEngine.t(), "Windows OCR", L::Models.t()],
        Direction => vec![L::Auto.t(), L::EnZh.t(), L::ZhEn.t()],
        Idle => vec![L::Now.t(), "30 s", "60 s", "120 s", "300 s"],
        Days => vec!["1 d", "7 d", "30 d", "90 d", L::Forever.t()],
        Limit => vec!["10", "20", "30", "50", "100", "500"],
        _ => vec![],
    }
}
pub(super) fn index(p: &Panel, k: Pref) -> usize {
    let c = &p.config.recognition;
    match k {
        Engine => c.windows_only as usize,
        Direction => c.direction,
        Idle => IDLES.iter().position(|&n| n == c.idle).unwrap_or(2),
        Days => DAYS.iter().position(|&n| n == c.days).unwrap_or(2),
        Limit => LIMITS.iter().position(|&n| n == c.limit).unwrap_or(2),
        _ => 0,
    }
}
pub(super) fn apply(p: &mut Panel, k: Pref, i: usize) {
    if k == Engine && i == 2 {
        std::thread::spawn(crate::models::manage);
        return;
    }
    if i >= choices(k).len() {
        return;
    }
    let c = &mut p.config.recognition;
    let smaller =
        (k == Limit && LIMITS[i] < c.limit) || (k == Days && DAYS[i] != 0 && (c.days == 0 || DAYS[i] < c.days));
    if smaller
        && unsafe {
            MessageBoxW(
                Some(p.hwnd),
                &HSTRING::from(L::Shorten.t()),
                w!("AirSnip"),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            )
        } != IDYES
    {
        return;
    }
    match k {
        Engine => c.windows_only = i == 1,
        Direction => c.direction = i,
        Idle => c.idle = IDLES[i],
        Days => c.days = DAYS[i],
        Limit => c.limit = LIMITS[i],
        _ => return,
    }
    p.config_dirty = true;
}

fn arrows(p: &Panel, row: &Row) -> [i32; 2] {
    let right = row.control.x + row.control.w;
    [right - (118. * p.scale) as i32, right - (80. * p.scale) as i32]
}
pub(super) fn draw_arrows(pm: &mut Pixmap, p: &Panel, row: &Row, i: usize) {
    for (n, x) in arrows(p, row).into_iter().enumerate() {
        if (n == 0 && i == 0) || (n == 1 && i + 1 == MenuTool::ALL.len()) {
            continue;
        }
        icon::draw(
            pm,
            if n == 0 { Icon::Up } else { Icon::Down },
            x as f32,
            (row.rect.y + row.rect.h / 2) as f32,
            18. * p.scale,
            p.palette.icon,
        );
    }
}
pub(super) fn try_move(p: &mut Panel, i: usize, x: i32) -> bool {
    let Some(super::controls::Item::Row(row)) = p
        .layout()
        .items
        .into_iter()
        .find(|item| matches!(item,super::controls::Item::Row(r) if r.id==R::Recognition(Pref::Tool(i))))
    else {
        return false;
    };
    for (n, center) in arrows(p, &row).into_iter().enumerate() {
        if (x - center).abs() < (17. * p.scale) as i32 {
            let j = if n == 0 {
                i.saturating_sub(1)
            } else {
                (i + 1).min(MenuTool::ALL.len() - 1)
            };
            p.config.recognition.order.swap(i, j);
            p.config_dirty = true;
            return true;
        }
    }
    false
}
