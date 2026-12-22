// SPDX-License-Identifier: GPL-3.0-only
//! PIN-7. Show the relevant parameters on demand. The source images stay unchanged.
use super::{card::Act, *};
use windows::Win32::{Foundation::COLORREF, UI::Controls::Dialogs::*};

fn color(hwnd: HWND, original: &str) -> Option<String> {
    let c = u32::from_str_radix(original.trim_start_matches('#'), 16).unwrap_or(0xffffff);
    let mut colors = [COLORREF(0xffffff); 16];
    let mut cfg = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: COLORREF(c.swap_bytes() >> 8),
        lpCustColors: colors.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    if !unsafe { ChooseColorW(&mut cfg) }.as_bool() {
        return None;
    }
    let value = cfg.rgbResult.0.swap_bytes() >> 8;
    Some(format!("#{value:06X}"))
}
impl Card {
    pub fn options(&mut self) {
        let mut s = self.images.style.clone();
        let mut list = vec![
            (L::Trim, s.trim),
            (L::Margin, false),
            (L::Radius, false),
            (L::Shadow, s.shadow),
            (L::Bg, false),
        ];
        if self.tool == Some(Tool::Combine) {
            list.extend([
                (L::Gap, false),
                (L::Width, false),
                (L::Labels, s.labels),
                (L::Columns, false),
            ]);
        }
        list.push((L::Reset, false));
        let entries = list
            .iter()
            .map(|&(l, on)| (l.t(), on.then_some(Icon::Check), l == L::Reset))
            .collect();
        let Some(i) = self.popup(Act::Style, entries) else {
            return;
        };
        let normal = &[0, 4, 8, 12, 16, 24, 32, 48, 64, 96];
        match list[i].0 {
            L::Trim => s.trim = !s.trim,
            L::Shadow => {
                s.shadow = !s.shadow;
                if s.shadow && s.margin < 14 {
                    s.margin = 16
                }
            }
            L::Labels => s.labels = !s.labels,
            L::Margin => s.margin = self.number(normal, s.margin),
            L::Gap => s.gap = self.number(normal, s.gap),
            L::Radius => s.radius = self.number(normal, s.radius),
            L::Columns => s.cols = self.number(&[1, 2, 3, 4, 5, 6, 8], s.cols),
            L::Width => s.width = self.number(&[0, 320, 480, 600, 720, 800, 960, 1080, 1280, 1600, 1920], s.width),
            L::Bg => {
                if let Some(bg) = color(self.hwnd, &s.bg) {
                    s.bg = bg
                } else {
                    return;
                }
            }
            L::Reset => {
                s = Default::default();
                if self.tool == Some(Tool::Image) {
                    self.images.reset();
                    return;
                }
            }
            _ => return,
        }
        self.images.style = s;
        self.compose();
    }
    fn number(&self, nums: &[usize], current: usize) -> usize {
        let entries = nums
            .iter()
            .map(|&n| {
                let label = match n {
                    0 if nums.contains(&1920) => L::Original.t(),
                    0 => "0",
                    1 => "1",
                    2 => "2",
                    3 => "3",
                    4 => "4",
                    5 => "5",
                    6 => "6",
                    8 => "8",
                    12 => "12",
                    16 => "16",
                    24 => "24",
                    32 => "32",
                    48 => "48",
                    64 => "64",
                    96 => "96",
                    320 => "320",
                    480 => "480",
                    600 => "600",
                    720 => "720",
                    800 => "800",
                    960 => "960",
                    1080 => "1080",
                    1280 => "1280",
                    1600 => "1600",
                    1920 => "1920",
                    _ => "",
                };
                (label, (n == current).then_some(Icon::Check), false)
            })
            .collect();
        self.popup(Act::Style, entries).map(|i| nums[i]).unwrap_or(current)
    }
}
