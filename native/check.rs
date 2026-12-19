#![windows_subsystem = "windows"]
// Optional user-initiated check. Never started by the bridge itself.
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::null_mut,
    thread::sleep,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, BOOL, HWND, LPARAM},
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn dialog(text: &str, kind: u32) -> i32 {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide("Trace | Bridge check").as_ptr(),
            kind,
        )
    }
}

#[derive(Default)]
struct Instances {
    panel: bool,
    apps: Vec<PathBuf>,
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    let found = &mut *(data as *mut Instances);
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut title = [0u16; 1024];
    let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
    let title = String::from_utf16_lossy(&title[..n as usize]);
    if title == "Trace | AD22" {
        found.panel = true;
    }
    if !title.contains("Altium Designer (22.") {
        return 1;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return 1;
    }
    let mut path = [0u16; 2048];
    let mut len = path.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len);
    CloseHandle(handle);
    if ok != 0 {
        let exe = PathBuf::from(String::from_utf16_lossy(&path[..len as usize]));
        if exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("X2.exe"))
        {
            found.apps.push(exe);
        }
    }
    1
}

fn connect(root: &Path) -> Result<(), String> {
    let mut found = Instances::default();
    unsafe {
        EnumWindows(Some(collect), &mut found as *mut Instances as isize);
    }
    if found.panel {
        return Ok(());
    }
    let [exe] = found.apps.as_slice() else {
        return Err("请打开一个 AD22 实例并激活已保存的工程。".into());
    };
    let project = root.join("bridge").join("Trace.PrjScr");
    let marker = root.join("bridge/ipc/started.txt");
    let before = fs::metadata(&marker).and_then(|m| m.modified()).ok();
    if !project.is_file()
        || !root.join("bridge/TracePanel.pas").is_file()
        || project.to_string_lossy().contains(['|', '"'])
    {
        return Err("请先在当前目录运行 Setup.cmd。".into());
    }
    // Use the installed Altium scripting entry point just like Connect-AD22.ps1.
    Command::new(exe)
        .raw_arg(format!(
            r#"-RScriptingSystem:RunScript(ProjectName="{}"|ProcName="StartTrace")"#,
            project.display()
        ))
        .spawn()
        .map_err(|e| e.to_string())?;
    for _ in 0..100 {
        sleep(Duration::from_millis(200));
        if let Ok(now) = fs::metadata(&marker).and_then(|m| m.modified()) {
            if Some(now) != before {
                return Ok(());
            }
        }
    }
    Err("未收到面板启动信号，请检查 AD22 的脚本提示。".into())
}

fn main() {
    let root = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    if dialog("连接正在运行的 AD22 并开始 120 秒只读自检？\n如未连接，将加载当前目录已配置的 Trace 面板。期间请暂停其他 Trace 请求。\n检查会读取工程概况和 AD 私有内存，结果保存在 bridge\\ipc\\diagnostic.json。完成后会弹窗提示。", MB_OKCANCEL|MB_ICONINFORMATION)!=IDOK{return}
    if let Err(e) = connect(&root) {
        dialog(&e, MB_OK | MB_ICONWARNING);
        return;
    }
    let result = Command::new(root.join("runtime/node.exe"))
        .arg(root.join("src/diagnose.js"))
        .current_dir(root)
        .creation_flags(0x08000000)
        .output();
    match result {
        Ok(o) if o.status.success() => {
            dialog(
                &String::from_utf8_lossy(&o.stdout),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        Ok(o) => {
            dialog(&String::from_utf8_lossy(&o.stderr), MB_OK | MB_ICONWARNING);
        }
        Err(_) => {
            dialog("请完整解压包含 runtime 的便携版。", MB_OK | MB_ICONWARNING);
        }
    }
}
