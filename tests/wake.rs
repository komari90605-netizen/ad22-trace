use std::{
    mem::zeroed,
    process::Command,
    ptr::{null, null_mut},
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[test]
fn helper_routes_click_only_to_the_matching_panel_across_processes() {
    let send = |key: &str| {
        Command::new(env!("CARGO_BIN_EXE_TraceWake"))
            .arg(key)
            .status()
            .unwrap()
            .success()
    };
    let key = format!("{:016x}", std::process::id());
    unsafe {
        let panel = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            wide("Trace | AD22").as_ptr(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            10,
            10,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!panel.is_null());
        let button = CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            wide(&format!("TraceWake-{key}")).as_ptr(),
            WS_CHILD,
            -100,
            -100,
            1,
            1,
            panel,
            42usize as _,
            null_mut(),
            null(),
        );
        assert!(!button.is_null());
        assert!(!send("invalid"));
        assert!(!send(&format!(
            "{:016x}",
            u64::from(std::process::id()) + 1
        )));
        let sample = Command::new(env!("CARGO_BIN_EXE_TraceWake"))
            .args([&key, "--memory"])
            .output()
            .unwrap();
        assert!(sample.status.success());
        let counters = String::from_utf8(sample.stdout).unwrap();
        let mut values = counters.split_whitespace();
        assert_eq!(
            values.next().unwrap().parse::<u32>().unwrap(),
            std::process::id()
        );
        assert!(values.next().unwrap().parse::<usize>().unwrap() > 0);
        assert!(send(&key));
        let mut msg = zeroed();
        assert_ne!(
            PeekMessageW(&mut msg, panel, WM_COMMAND, WM_COMMAND, PM_REMOVE),
            0
        );
        assert_eq!(msg.lParam, button as isize);
        assert_eq!(msg.wParam, 42);
        assert_eq!(
            PeekMessageW(&mut msg, panel, WM_COMMAND, WM_COMMAND, PM_REMOVE),
            0
        );
        DestroyWindow(panel);
        assert!(!send(&key));
    }
}
