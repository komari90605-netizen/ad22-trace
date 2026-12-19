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

fn action(key: &str, sample: bool) -> bool {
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
                if sample {
                    return memory(panel);
                }
                // VCL dispatches BN_CLICKED to the child identified by lParam.
                let id = (GetDlgCtrlID(button) as u16) as usize;
                return PostMessageW(panel, WM_COMMAND, id, button as isize) != 0;
            }
        }
    }
}

// Only the optional self-test requests counters. Never read application data.
unsafe fn memory(panel: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::{ProcessStatus::*, Threading::*},
    };
    let mut pid = 0;
    GetWindowThreadProcessId(panel, &mut pid);
    let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
    if handle.is_null() {
        return false;
    }
    let mut info: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
    info.cb = std::mem::size_of_val(&info) as u32;
    let ok = GetProcessMemoryInfo(
        handle,
        (&mut info as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
        info.cb,
    ) != 0;
    CloseHandle(handle);
    if ok {
        println!("{} {}", pid, info.PrivateUsage);
    }
    ok
}

fn main() -> ExitCode {
    let sample = std::env::args().nth(2).as_deref() == Some("--memory");
    if std::env::args()
        .nth(1)
        .is_some_and(|key| action(&key, sample))
    {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
