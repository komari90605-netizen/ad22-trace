#![windows_subsystem = "windows"]
// A short-lived notifier. No window activation and no request data in the message.
// Based on the off-screen button approach in salitronic/eda-agent (aeba190).
use std::{
    process::ExitCode,
    ptr::{null, null_mut},
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn notify(key: &str) -> bool {
    if key.len() != 16 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    let title = wide("Trace | AD22");
    let caption = wide(&format!("TraceWake-{key}"));
    unsafe {
        let mut panel = null_mut();
        loop {
            panel = FindWindowExW(null_mut(), panel, null(), title.as_ptr());
            if panel.is_null() {
                return false;
            }
            let button = FindWindowExW(panel, null_mut(), null(), caption.as_ptr());
            if !button.is_null() && GetParent(button) == panel {
                // VCL dispatches BN_CLICKED to the child identified by lParam.
                let id = (GetDlgCtrlID(button) as u16) as usize;
                return PostMessageW(panel, WM_COMMAND, id, button as isize) != 0;
            }
        }
    }
}

fn main() -> ExitCode {
    if std::env::args().nth(1).is_some_and(|key| notify(&key)) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
