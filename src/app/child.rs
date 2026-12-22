// SPDX-License-Identifier: GPL-3.0-only
//! OCR-14/15. A private job keeps an interrupted application from orphaning a local model.
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::Child,
};
use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};

pub(crate) fn lifetime(child: &Child) -> windows::core::Result<OwnedHandle> {
    // SAFETY: the job handle is non-inheritable and has exactly one owner. The child
    // retains its own process handle. Windows closes our job even on abnormal exit.
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        let owner = OwnedHandle::from_raw_handle(job.0);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&limits) as u32,
        )?;
        AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()))?;
        Ok(owner)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn child_is_bound_to_windows_job() {
        use std::{
            os::windows::process::CommandExt,
            process::{Command, Stdio},
            time::{Duration, Instant},
        };
        let mut helper = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "app::child::tests::blocked_child"])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let owner = super::lifetime(&helper).unwrap();
        assert!(helper.try_wait().unwrap().is_none());
        drop(owner);
        let start = Instant::now();
        while helper.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(3) {
                let _ = helper.kill();
                let _ = helper.wait();
                panic!("job did not stop process")
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    #[test]
    #[ignore = "Only invoked as a child by child_is_bound_to_windows_job"]
    fn blocked_child() {
        if std::env::args().any(|a| a == "--exact") {
            std::thread::sleep(std::time::Duration::from_secs(8));
        }
    }
}
