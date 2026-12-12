#![windows_subsystem = "windows"]
mod model;
mod paint;
use model::*;
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::TryRecvError,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{Dialogs::*, EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETSEL},
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::*,
        WindowsAndMessaging::*,
    },
};

fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}
thread_local! {static APP:RefCell<App>=RefCell::new(App::default());}
const PICK: u32 = WM_APP + 1;
const CHOOSE: u32 = WM_APP + 2;
unsafe fn open_dialog(hwnd: HWND) -> Option<PathBuf> {
    let mut buf = [0u16; 32768];
    let filter = wide("Trace (*.drawio)\0*.drawio\0");
    let initial = wide(&root().join("output").to_string_lossy());
    let mut ofn: OPENFILENAMEW = zeroed();
    ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrInitialDir = initial.as_ptr();
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
    if GetOpenFileNameW(&mut ofn) == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0)?]).into())
}
unsafe fn choose(hwnd: HWND, choices: &[serde_json::Value]) -> Option<String> {
    let menu = CreatePopupMenu();
    AppendMenuW(
        menu,
        MF_DISABLED | MF_GRAYED,
        0,
        wide("选择目标原理图").as_ptr(),
    );
    for (n, v) in choices.iter().enumerate() {
        let title = format!(
            "{}    {}",
            s(&v["sheet"]),
            refs(v).chars().take(45).collect::<String>()
        );
        AppendMenuW(
            menu,
            MF_STRING,
            n + 1,
            wide(&title.replace('&', "&&")).as_ptr(),
        );
    }
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    let n = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    if n > 0 {
        Some(s(&choices[n as usize - 1]["sheet"]).into())
    } else {
        None
    }
}
unsafe fn load(m: &mut App, file: PathBuf) {
    if m.pending.is_none() {
        m.file = file;
        m.start("open", "")
    }
}
unsafe fn action(hwnd: HWND, m: &mut App, j: usize) {
    match j {
        0 if m.pending.is_none() => {
            PostMessageW(hwnd, PICK, 0, 0);
        }
        1 => m.start("open", ""),
        2 => m.start("clear", ""),
        3 | 5 => m.zoom(
            (m.width() / 2, m.height / 2),
            if j == 3 { 0.8 } else { 1.25 },
        ),
        4 => m.fit(),
        _ => {}
    }
}
unsafe fn update(hwnd: HWND, m: &App) {
    if m.pending.is_some() {
        SetTimer(hwnd, 1, 60, None);
    } else {
        KillTimer(hwnd, 1);
    }
    InvalidateRect(hwnd, null(), 0);
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Modal dialogs pump messages. Never hold a mutable model borrow across them.
    match msg {
        PICK => {
            if let Some(path) = open_dialog(hwnd) {
                APP.with_borrow_mut(|m| {
                    load(m, path);
                    update(hwnd, m)
                })
            }
            return 0;
        }
        CHOOSE => {
            let choices = APP.with_borrow(|m| m.diagram["picker"].clone());
            let sheet = choose(hwnd, list(&choices));
            APP.with_borrow_mut(|m| {
                if let Some(s) = sheet {
                    m.start("locate", &s)
                } else {
                    m.status = "已取消定位".into()
                }
                update(hwnd, m)
            });
            return 0;
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        _ => {}
    }
    APP.with(|model| {
        let Ok(mut borrowed) = model.try_borrow_mut() else {
            return DefWindowProcW(hwnd, msg, w, l);
        };
        let m = &mut *borrowed;
        let pos = |x: i32| (x as f64 / m.dpi).round() as i32;
        let (x, y) = (pos(l as i16 as i32), pos((l >> 16) as i16 as i32));
        match msg {
            WM_GETMINMAXINFO => {
                let info = &mut *(l as *mut MINMAXINFO);
                info.ptMinTrackSize = POINT {
                    x: (910. * m.dpi) as i32,
                    y: (510. * m.dpi) as i32,
                };
                return 0;
            }
            WM_COMMAND if w & 0xffff == 101 && (w >> 16) as u32 == EN_CHANGE => {
                let mut buf = [0u16; 257];
                let n = GetWindowTextW(l as HWND, buf.as_mut_ptr(), buf.len() as i32);
                m.search(&String::from_utf16_lossy(&buf[..n as usize]));
            }
            WM_SIZE if w != SIZE_MINIMIZED as usize => {
                m.width = pos(l as u16 as i32);
                m.height = pos((l >> 16) as u16 as i32);
                let edit = GetDlgItem(hwnd, 101);
                if !edit.is_null() {
                    let px = |x: i32| (x as f64 * m.dpi).round() as i32;
                    MoveWindow(edit, px(m.width() + 16), px(135), px(SIDE - 32), px(30), 1);
                }
                m.scroll = m.scroll.min(m.max_scroll());
                if m.fitted {
                    m.fit()
                }
            }
            WM_PAINT => {
                paint::paint(hwnd, m);
                return 0;
            }
            WM_TIMER if w == 1 => {
                let Some(rx) = m.pending.as_ref() else {
                    KillTimer(hwnd, 1);
                    return 0;
                };
                let result = match rx.try_recv() {
                    Ok(v) => v,
                    Err(TryRecvError::Empty) => return 0,
                    _ => Err("读取任务已中断".into()),
                };
                if let Some(v) = m.complete(result) {
                    m.diagram["picker"] = v["choices"].clone();
                    PostMessageW(hwnd, CHOOSE, 0, 0);
                }
            }
            WM_DROPFILES => {
                let drop = w as HDROP;
                let mut buf = [0u16; 32768];
                let n = DragQueryFileW(drop, 0, buf.as_mut_ptr(), buf.len() as u32);
                DragFinish(drop);
                if n > 0 {
                    load(m, String::from_utf16_lossy(&buf[..n as usize]).into())
                }
            }
            WM_KEYDOWN => match w as u16 {
                0x4f if GetKeyState(VK_CONTROL as i32) < 0 => action(hwnd, m, 0),
                VK_F5 => action(hwnd, m, 1),
                VK_ESCAPE => action(hwnd, m, 2),
                0x30 => action(hwnd, m, 4),
                VK_OEM_MINUS | VK_SUBTRACT => action(hwnd, m, 3),
                VK_OEM_PLUS | VK_ADD => action(hwnd, m, 5),
                VK_RETURN => m.start("locate", ""),
                _ => {
                    drop(borrowed);
                    return DefWindowProcW(hwnd, msg, w, l);
                }
            },
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetFocus(hwnd);
                if y < TOP {
                    if let Some(j) = paint::buttons(m.width)
                        .iter()
                        .position(|(r, _)| contains(*r, (x, y)))
                    {
                        action(hwnd, m, j)
                    }
                } else if y < m.height - FOOT {
                    if let Some(idx) = m.hit((x, y)) {
                        if m.pending.is_none() {
                            m.selected = Some(idx);
                            if x >= m.width() {
                                let p = m.items[idx].center();
                                m.fitted = false;
                                m.scale = m.scale.max(1.);
                                m.focus(p)
                            } else {
                                let t = idx as i32 * ROW;
                                if t < m.scroll || t + ROW > m.scroll + m.height - FOOT - FIRST {
                                    m.scroll = t.min(m.max_scroll())
                                }
                            }
                            if msg == WM_LBUTTONDBLCLK {
                                m.start("locate", "")
                            }
                        }
                    } else if x < m.width() {
                        m.drag = Some((x, y));
                        SetCapture(hwnd);
                    }
                }
            }
            WM_MOUSEMOVE if m.drag.is_some() => {
                let (a, b) = m.drag.replace((x, y)).unwrap();
                m.origin.0 += (x - a) as f64;
                m.origin.1 += (y - b) as f64;
                m.fitted = false
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if m.drag.take().is_some() {
                    ReleaseCapture();
                }
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut p);
                let steps = (w >> 16) as i16 as f64 / 120.;
                if pos(p.x) >= m.width() {
                    m.scroll = (m.scroll - (steps * 90.) as i32).clamp(0, m.max_scroll())
                } else {
                    m.zoom((pos(p.x), pos(p.y)), 1.15_f64.powf(steps))
                }
            }
            _ => {
                drop(borrowed);
                return DefWindowProcW(hwnd, msg, w, l);
            }
        }
        update(hwnd, m);
        0
    })
}
fn main() {
    unsafe {
        SetProcessDPIAware();
        let dpi = GetDpiForSystem() as f64 / 96.;
        let mut demo = false;
        let mut file = None;
        for arg in std::env::args_os().skip(1) {
            if arg == "--demo" {
                demo = true
            } else {
                file = Some(std::env::current_dir().unwrap_or_default().join(arg))
            }
        }
        if file.is_none() {
            if demo {
                file = Some(root().join("examples/Aurora.drawio"))
            } else if let Ok(entries) = std::fs::read_dir(root().join("output")) {
                file = entries
                    .flatten()
                    .map(|f| f.path())
                    .filter(|p| {
                        p.extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("drawio"))
                    })
                    .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
            }
        }
        APP.with_borrow_mut(|m| {
            m.demo = demo;
            m.dpi = dpi;
            m.scale = 1.;
            m.fitted = true;
            m.status = "按 Ctrl + O 打开框图".into()
        });
        let name = wide("TraceAD22Native");
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: name.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let hwnd = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            name.as_ptr(),
            wide(if demo {
                "Trace  ·  模拟工程"
            } else {
                "Trace  ·  搜索预览版"
            })
            .as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            ((1440. * dpi) as i32).min(GetSystemMetrics(SM_CXSCREEN) * 9 / 10),
            ((840. * dpi) as i32).min(GetSystemMetrics(SM_CYSCREEN) * 9 / 10),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let edit = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            wide("EDIT").as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            hwnd,
            101 as HMENU,
            instance,
            null(),
        );
        let font = CreateFontW(
            -(16. * dpi) as i32,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Microsoft YaHei UI").as_ptr(),
        );
        SendMessageW(edit, WM_SETFONT, font as usize, 1);
        SendMessageW(edit, EM_SETLIMITTEXT, 256, 0);
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            1,
            wide("查位号、网络或模块  Ctrl+F").as_ptr() as isize,
        );
        ShowWindow(hwnd, SW_SHOW);
        if let Some(file) = file {
            APP.with_borrow_mut(|m| {
                load(m, file);
                update(hwnd, m)
            })
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN {
                let key = msg.wParam as u16;
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                if ctrl && key == 0x46 {
                    SetFocus(edit);
                    SendMessageW(edit, EM_SETSEL, 0, -1);
                    continue;
                }
                if key == VK_F3 || (msg.hwnd == edit && key == VK_RETURN) {
                    APP.with_borrow_mut(|m| {
                        m.next_match(GetKeyState(VK_SHIFT as i32) < 0);
                        update(hwnd, m)
                    });
                    continue;
                }
                if msg.hwnd == edit && key == VK_ESCAPE {
                    SetWindowTextW(edit, wide("").as_ptr());
                    SetFocus(hwnd);
                    continue;
                }
                if msg.hwnd == edit && (key == VK_F5 || (key == 0x4f && ctrl)) {
                    SetFocus(hwnd);
                    PostMessageW(hwnd, msg.message, msg.wParam, msg.lParam);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DeleteObject(font);
    }
}
