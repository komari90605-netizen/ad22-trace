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
        Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
        WindowsAndMessaging::*,
    },
};

fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}
thread_local! {static APP:RefCell<App>=RefCell::new(App::default());}
const PICK: u32 = WM_APP + 1;
const CHOOSE: u32 = WM_APP + 2;
const PIN: usize = 6;

unsafe fn is_topmost(hwnd: HWND) -> bool {
    GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0
}

unsafe fn toggle_topmost(hwnd: HWND) -> bool {
    let was_pinned = is_topmost(hwnd);
    let after = if was_pinned {
        HWND_NOTOPMOST
    } else {
        HWND_TOPMOST
    };
    SetWindowPos(
        hwnd,
        after,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
    ) != 0
        && is_topmost(hwnd) != was_pinned
}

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
        PIN => {
            if !toggle_topmost(hwnd) {
                m.status = "无法切换窗口置顶，请重试".into();
            }
        }
        _ => {}
    }
}
unsafe fn update(hwnd: HWND, m: &App) {
    if m.pending.is_some() {
        SetTimer(hwnd, 1, 20, None);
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
            WM_SIZE if w != SIZE_MINIMIZED as usize => {
                m.width = pos(l as u16 as i32);
                m.height = pos((l >> 16) as u16 as i32);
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
                VK_T if GetKeyState(VK_CONTROL as i32) < 0 => {
                    // Bit 30 is set for automatic repeats while T is held.
                    if l & (1 << 30) == 0 {
                        action(hwnd, m, PIN)
                    }
                }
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
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
                // Pan over any canvas content, without changing the selection.
                if m.drag.is_none()
                    && (0..m.width()).contains(&x)
                    && (TOP..m.height - FOOT).contains(&y)
                {
                    m.drag = Some((PanButton::Right, x, y));
                    SetCapture(hwnd);
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if m.drag.is_none() => {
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
                        m.drag = Some((PanButton::Left, x, y));
                        SetCapture(hwnd);
                    }
                }
            }
            WM_MOUSEMOVE if m.drag.is_some() => m.pan_to(x, y),
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let button = if msg == WM_RBUTTONUP {
                    PanButton::Right
                } else {
                    PanButton::Left
                };
                if m.drag.is_some_and(|d| d.0 == button) {
                    m.pan_to(x, y);
                    m.drag = None;
                    ReleaseCapture();
                }
            }
            WM_CAPTURECHANGED => m.drag = None,
            WM_CANCELMODE => {
                m.drag = None;
                drop(borrowed);
                return DefWindowProcW(hwnd, msg, w, l);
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
                "Trace  ·  AD22 电路导航"
            })
            .as_ptr(),
            WS_OVERLAPPEDWINDOW,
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
        ShowWindow(hwnd, SW_SHOW);
        if let Some(file) = file {
            APP.with_borrow_mut(|m| {
                load(m, file);
                update(hwnd, m)
            })
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn test_window() -> HWND {
        let hwnd = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW,
            15,
            25,
            910,
            510,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!hwnd.is_null());
        hwnd
    }

    #[test]
    fn right_pan_works_over_modules_wires_labels_and_background() {
        let hwnd = unsafe { test_window() };
        let send = |msg, x: i32, y: i32| unsafe {
            proc(
                hwnd,
                msg,
                0,
                ((y as u16 as u32) << 16 | x as u16 as u32) as isize,
            )
        };
        APP.with_borrow_mut(|m| {
            m.width = 910;
            m.height = 510;
            m.dpi = 1.5;
            m.action = "open".into();
            m.complete(Ok(serde_json::json!({
                "verified":true,
                "plan":{"modules":[{"id":"a"}],"links":[{"id":"b","label":"GND"}]},
                "geometry":{"a":{"x":50,"y":50,"width":40,"height":40},
                            "b":{"points":[{"x":100,"y":100},{"x":200,"y":100}]}}
            })));
        });
        for (x, y, hit) in [
            (140, 140, Some(0)),
            (220, 200, Some(1)),
            (300, 210, Some(1)),
            (50, 350, None),
        ] {
            APP.with_borrow_mut(|m| {
                m.origin = (0., 0.);
                m.scale = 2.;
                m.selected = Some(if hit == Some(0) { 1 } else { 0 });
                assert_eq!(m.hit((x, y)), hit);
            });
            send(WM_RBUTTONDOWN, x * 3 / 2, y * 3 / 2);
            assert_eq!(unsafe { GetCapture() }, hwnd);
            send(WM_MOUSEMOVE, x * 3 / 2 + 30, y * 3 / 2 - 45);
            send(WM_LBUTTONUP, 0, 0);
            APP.with_borrow(|m| assert_eq!(m.origin, (20., -30.)));
            send(WM_RBUTTONUP, -15, 900);
            send(WM_MOUSEMOVE, 0, 0);
            APP.with_borrow(|m| {
                assert_eq!(m.origin, (-10. - x as f64, 600. - y as f64));
                assert_eq!(m.scale, 2.);
                assert!(m.drag.is_none() && !m.fitted && m.pending.is_none());
                assert_eq!(m.selected, Some(if hit == Some(0) { 1 } else { 0 }));
            });
        }
        unsafe {
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn pan_respects_canvas_bounds_capture_loss_and_left_drag() {
        let hwnd = unsafe { test_window() };
        let send = |msg, x, y| unsafe { proc(hwnd, msg, 0, (y << 16 | x) as isize) };
        APP.with_borrow_mut(|m| {
            m.width = 910;
            m.height = 510;
            m.dpi = 1.;
            m.fit();
        });
        for (x, y) in [(100, TOP - 1), (910 - SIDE, 200), (100, 510 - FOOT)] {
            send(WM_RBUTTONDOWN, x, y);
            APP.with_borrow(|m| assert!(m.drag.is_none()));
            send(WM_RBUTTONUP, x, y);
        }
        send(WM_RBUTTONDOWN, 100, 200);
        send(WM_RBUTTONUP, 100, 200);
        APP.with_borrow(|m| assert!(m.fitted && m.drag.is_none()));
        send(WM_RBUTTONDBLCLK, 100, 200);
        send(WM_MOUSEMOVE, 130, 210);
        send(WM_CAPTURECHANGED, 0, 0);
        send(WM_MOUSEMOVE, 120, 270);
        send(WM_LBUTTONDOWN, 120, 270);
        send(WM_RBUTTONUP, 0, 0);
        send(WM_LBUTTONUP, 110, 250);
        send(WM_RBUTTONDOWN, 110, 250);
        send(WM_CANCELMODE, 0, 0);
        send(WM_MOUSEMOVE, 200, 300);
        APP.with_borrow(|m| {
            assert_eq!(m.origin, (20., -10.));
            assert!(m.drag.is_none());
        });
        unsafe {
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn pin_button_fits_toolbar_and_toggles_real_window_without_moving_it() {
        for width in [894, 1440] {
            let toolbar = paint::buttons(width);
            let mut edge = 157;
            for ((x, y, w, h), _) in toolbar {
                assert!(x > edge && y >= 0 && y + h <= TOP);
                edge = x + w;
            }
            assert!(edge <= width);
            assert_eq!(toolbar[PIN].1, "保持顶层");
        }
        unsafe {
            let hwnd = test_window();
            let bounds = || {
                let mut r: RECT = zeroed();
                assert_ne!(GetWindowRect(hwnd, &mut r), 0);
                (r.left, r.top, r.right, r.bottom)
            };
            let original = bounds();
            let mut m = App::default();
            assert!(!is_topmost(hwnd));
            for pinned in [true, false] {
                action(hwnd, &mut m, PIN);
                assert_eq!(is_topmost(hwnd), pinned);
                assert_eq!(bounds(), original);
                assert!(m.pending.is_none());
                assert!(m.status.is_empty());
            }
            DestroyWindow(hwnd);
        }
    }
}
