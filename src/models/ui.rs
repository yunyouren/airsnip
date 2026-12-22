// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use windows::{
    Win32::{
        System::Com::*,
        UI::{Controls::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, w},
};
fn choose(title: &str, body: &str, labels: &[String]) -> usize {
    let title = HSTRING::from(title);
    let body = HSTRING::from(body);
    let strings: Vec<_> = labels.iter().map(|s| HSTRING::from(s.as_str())).collect();
    let buttons: Vec<_> = strings
        .iter()
        .enumerate()
        .map(|(i, s)| TASKDIALOG_BUTTON {
            nButtonID: 100 + i as i32,
            pszButtonText: PCWSTR(s.as_ptr()),
        })
        .collect();
    let cfg = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        pszWindowTitle: w!("AirSnip OCR"),
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(body.as_ptr()),
        dwFlags: TDF_USE_COMMAND_LINKS | TDF_ALLOW_DIALOG_CANCELLATION,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        ..Default::default()
    };
    let mut clicked = 0;
    // All strings and button storage live until the modal call returns.
    unsafe {
        let _ = TaskDialogIndirect(&cfg, Some(&mut clicked), None, None);
    }
    (clicked - 100) as usize
}
pub(super) struct Progress {
    dialog: Option<IProgressDialog>,
    initialized: bool,
}
impl Progress {
    #[cfg(test)]
    pub(super) fn silent() -> Self {
        Self {
            dialog: None,
            initialized: false,
        }
    }
    fn new() -> Self {
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let dialog = CoCreateInstance::<_, IProgressDialog>(&CLSID_ProgressDialog, None, CLSCTX_INPROC_SERVER).ok();
            if let Some(d) = &dialog {
                let _ = d.SetTitle(w!("AirSnip OCR"));
                let _ = d.StartProgressDialog(None, None, PROGDLG_NORMAL, None);
            }
            Self { dialog, initialized }
        }
    }
    pub(super) fn update(&self, file: &str, n: usize, total: Option<usize>) -> Result<()> {
        if let Some(d) = &self.dialog {
            unsafe {
                if d.HasUserCancelled().as_bool() {
                    return Err(String::new());
                }
                let _ = d.SetLine(1, &HSTRING::from(file), false, None);
                let _ = d.SetLine(2, &HSTRING::from(format!("{:.1} MB", n as f64 / 1e6)), false, None);
                if let Some(t) = total {
                    let _ = d.SetProgress64(n as u64, t as u64);
                }
            }
        }
        Ok(())
    }
}
impl Drop for Progress {
    fn drop(&mut self) {
        unsafe {
            if let Some(d) = self.dialog.take() {
                let _ = d.StopProgressDialog();
            }
            if self.initialized {
                CoUninitialize()
            }
        }
    }
}
pub(super) fn install(pack: Pack, root: &Path, force: bool) -> bool {
    let amount = match pack {
        Ocr => "32 MB · PyPI",
        Formula => "196 MB · PyPI / RapidAI",
        Translation => "180 MB · Argos / PyPI / GitHub",
        Runtime => "",
    };
    if choose(
        pack.name(),
        &format!("{}\n{amount}", L::GetModels.t()),
        &[L::InstallModel.t().into()],
    ) != 0
    {
        return false;
    }
    if pack == Ocr {
        crate::overlay::shutdown_ocr();
    }
    loop {
        let result = fetch(pack, root, &Progress::new(), force);
        match result {
            Ok(()) => return true,
            Err(e) if e.is_empty() => return false,
            Err(e) => {
                if choose(pack.name(), &e, &[L::Retry.t().into()]) != 0 {
                    return false;
                }
            }
        }
    }
}
pub(super) fn manager(root: &Path) {
    loop {
        let labels = PACKS.map(|p| {
            let size: u64 = p
                .files()
                .iter()
                .filter_map(|(_, _, f)| root.join(f).metadata().ok())
                .map(|m| m.len())
                .sum();
            format!(
                "{}\n{:.1} MB  {}",
                p.name(),
                size as f64 / 1e6,
                if p.ready(root) { "✓" } else { L::MissingModel.t() }
            )
        });
        let Some(&p) = PACKS.get(choose(L::Models.t(), &root.display().to_string(), &labels)) else {
            return;
        };
        if !p.files().iter().any(|(_, _, file)| root.join(file).is_file()) {
            install(p, root, false);
            continue;
        }
        match choose(
            p.name(),
            &root.display().to_string(),
            &[L::RefreshModel.t().into(), L::DeleteModel.t().into()],
        ) {
            0 => {
                install(p, root, true);
            }
            1 => unsafe {
                if MessageBoxW(
                    None,
                    &HSTRING::from(format!("{} · {}?", L::DeleteModel.t(), p.name())),
                    w!("AirSnip OCR"),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) == IDYES
                    && let Err(e) = p.remove(root)
                {
                    let _ = MessageBoxW(None, &HSTRING::from(e), w!("AirSnip OCR"), MB_OK | MB_ICONERROR);
                }
            },
            _ => {}
        }
    }
}
