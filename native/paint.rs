use super::{model::*, wide};
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};
const INK: u32 = 0x173449;
const MUTED: u32 = 0x5d7385;
const TEAL: u32 = 0x00796b;
const BG: u32 = 0xf4f7fa;
const HAIR: u32 = 0xd7e1e8;
const WHITE: u32 = 0xffffff;
fn rgb(v: u32) -> u32 {
    v.swap_bytes() >> 8
}
fn accent(k: &str) -> u32 {
    match k {
        "power" => 0xb96512,
        "control" => TEAL,
        "io" => 0x2466b0,
        "analog" => 0x8447ac,
        "memory" => 0x535fc2,
        _ => 0x49667d,
    }
}
pub fn buttons(w: i32) -> [(Rect, &'static str); 6] {
    [
        ((w - 452, 16, 86, 36), "打开文件"),
        ((w - 359, 16, 86, 36), "重新验证"),
        ((w - 266, 16, 86, 36), "清除高亮"),
        ((w - 166, 16, 35, 36), "−"),
        ((w - 128, 16, 72, 36), "适应"),
        ((w - 53, 16, 35, 36), "+"),
    ]
}
struct Pen(HDC);
impl Pen {
    unsafe fn area(&self, (x, y, w, h): Rect, fill: u32, edge: u32, r: i32, size: i32) {
        let brush = CreateSolidBrush(rgb(fill));
        let pen = CreatePen(PS_SOLID, size, rgb(edge));
        let oldb = SelectObject(self.0, brush);
        let oldp = SelectObject(self.0, pen);
        RoundRect(self.0, x, y, x + w, y + h, r, r);
        SelectObject(self.0, oldp);
        SelectObject(self.0, oldb);
        DeleteObject(pen);
        DeleteObject(brush);
    }
    unsafe fn line(&self, a: (i32, i32), b: (i32, i32), color: u32, size: i32) {
        let pen = CreatePen(PS_SOLID, size, rgb(color));
        let old = SelectObject(self.0, pen);
        MoveToEx(self.0, a.0, a.1, null_mut());
        LineTo(self.0, b.0, b.1);
        SelectObject(self.0, old);
        DeleteObject(pen);
    }
    unsafe fn text(
        &self,
        (x, y, w, h): Rect,
        t: &str,
        size: i32,
        c: u32,
        bold: bool,
        center: bool,
    ) {
        if w <= 0 || h <= 0 {
            return;
        }
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { 700 } else { 400 },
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
        let old = SelectObject(self.0, font);
        SetTextColor(self.0, rgb(c));
        let mut rect = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        DrawTextW(
            self.0,
            wide(t).as_ptr(),
            -1,
            &mut rect,
            DT_VCENTER
                | DT_SINGLELINE
                | DT_NOPREFIX
                | DT_END_ELLIPSIS
                | if center { DT_CENTER } else { DT_LEFT },
        );
        SelectObject(self.0, old);
        DeleteObject(font);
    }
    unsafe fn arrow(&self, a: (i32, i32), b: (i32, i32), color: u32) {
        let ang = ((a.1 - b.1) as f64).atan2((a.0 - b.0) as f64);
        for t in [ang - 0.48, ang + 0.48] {
            self.line(
                b,
                (b.0 + (t.cos() * 9.) as i32, b.1 + (t.sin() * 9.) as i32),
                color,
                2,
            )
        }
    }
    unsafe fn graph(&self, m: &App) {
        let (cw, h) = (m.width(), m.height);
        let saved = SaveDC(self.0);
        IntersectClipRect(self.0, 0, TOP, cw, h - FOOT);
        for x in (m.origin.0.rem_euclid(24.) as i32..cw).step_by(24) {
            for y in (m.origin.1.rem_euclid(24.) as i32..h).step_by(24) {
                SetPixelV(self.0, x, y, rgb(0xd6e2eb));
            }
        }
        if m.items.is_empty() {
            self.text(
                (0, h / 2 - 41, cw, 38),
                "打开电路逻辑框图",
                24,
                INK,
                true,
                true,
            );
            self.text(
                (0, h / 2 + 6, cw, 26),
                "拖入带 Trace 映射的 .drawio 文件，或按 Ctrl + O",
                15,
                MUTED,
                false,
                true,
            );
        }
        for (idx, i) in m.items.iter().enumerate().skip(m.modules) {
            let active = m.selected == Some(idx);
            let c = if active { TEAL } else { 0x6a8499 };
            let p: Vec<_> = i.points.iter().map(|v| m.map(*v)).collect();
            for pair in p.windows(2) {
                self.line(pair[0], pair[1], c, if active { 4 } else { 2 })
            }
            let n = p.len();
            if i.direction != "none" {
                self.arrow(p[n - 2], p[n - 1], c)
            }
            if i.direction == "both" {
                self.arrow(p[1], p[0], c)
            }
        }
        for (idx, i) in m.items.iter().enumerate().skip(m.modules) {
            let active = m.selected == Some(idx);
            let r = m.label_box(i);
            self.area(
                r,
                if active { TEAL } else { WHITE },
                if active { TEAL } else { HAIR },
                9,
                1,
            );
            self.text(
                r,
                &i.label,
                (13. * m.scale.clamp(0.78, 1.35)) as i32,
                if active { WHITE } else { INK },
                true,
                true,
            );
        }
        for (idx, i) in m.items.iter().enumerate().take(m.modules) {
            let (x, y) = m.map(i.area.0);
            let (a, b) = m.map(i.area.1);
            if x > cw || y > h || a < 0 || b < 0 {
                continue;
            }
            let (w, h) = (a - x, b - y);
            let active = m.selected == Some(idx);
            let c = accent(&i.kind);
            self.area((x, y + 3, w, h), 0xe2e9ee, 0xe2e9ee, 14, 1);
            self.area(
                (x, y, w, h),
                if active { 0xe5f7f2 } else { WHITE },
                if active { TEAL } else { 0xb8cbd8 },
                14,
                if active { 3 } else { 1 },
            );
            self.area((x + 2, y + h / 4, 4, h / 2), c, c, 4, 1);
            let size = (17. * m.scale).clamp(10., 32.) as i32;
            self.text(
                (x + 6, y + h / 2 - size - 3, w - 12, size + 4),
                &i.label,
                size,
                c,
                true,
                true,
            );
            if h > 30 {
                self.text(
                    (x + 8, y + h / 2 + 3, w - 16, size + 3),
                    &i.detail,
                    (size - 3).max(9),
                    MUTED,
                    false,
                    true,
                )
            }
        }
        RestoreDC(self.0, saved);
    }
    unsafe fn draw(&self, m: &App) {
        let (w, h, cw) = (m.width, m.height, m.width());
        SetBkMode(self.0, TRANSPARENT as i32);
        self.area((0, 0, w, h), BG, BG, 0, 1);
        self.graph(m);
        self.area((0, 0, w, TOP), WHITE, WHITE, 0, 1);
        self.line((0, TOP - 1), (w, TOP - 1), HAIR, 1);
        self.area((18, 15, 38, 38), TEAL, TEAL, 12, 1);
        self.text((18, 13, 38, 38), "T", 26, WHITE, true, true);
        self.text((68, 11, 86, 27), "Trace", 21, INK, true, false);
        self.text(
            (68, 36, 89, 19),
            if m.demo { "模拟工程" } else { "AD22" },
            12,
            TEAL,
            true,
            false,
        );
        let name = m.file.file_name().unwrap_or_default().to_string_lossy();
        self.text(
            (157, 10, w - 620, 27),
            if name.is_empty() {
                "未打开文件"
            } else {
                &name
            },
            15,
            INK,
            true,
            false,
        );
        self.text(
            (157, 36, w - 620, 20),
            s(&m.diagram["plan"]["title"]),
            12,
            MUTED,
            false,
            false,
        );
        for (j, (r, t)) in buttons(w).iter().enumerate() {
            self.area(
                *r,
                if j == 0 { TEAL } else { WHITE },
                if j == 0 { TEAL } else { HAIR },
                10,
                1,
            );
            self.text(
                *r,
                t,
                if j == 3 || j == 5 { 20 } else { 14 },
                if j == 0 { WHITE } else { INK },
                false,
                true,
            );
        }
        self.area((cw, TOP, SIDE, h - TOP), WHITE, WHITE, 0, 1);
        self.line((cw, TOP), (cw, h), HAIR, 1);
        self.text(
            (cw + 18, TOP + 11, 220, 23),
            "映射索引",
            16,
            INK,
            true,
            false,
        );
        self.text(
            (cw + 18, TOP + 36, 220, 22),
            &if m.query.is_empty() {
                format!(
                    "{} 个模块    /    {} 条连线",
                    m.modules,
                    m.items.len() - m.modules
                )
            } else if m.matches.is_empty() {
                "没有匹配项".into()
            } else {
                let pos = m
                    .matches
                    .iter()
                    .position(|&idx| Some(idx) == m.selected)
                    .map(|n| n + 1)
                    .unwrap_or(0);
                format!("匹配 {pos} / {}   ·   F3 下一个", m.matches.len())
            },
            13,
            MUTED,
            false,
            false,
        );
        let save = SaveDC(self.0);
        IntersectClipRect(self.0, cw, FIRST, w, h - FOOT);
        for (idx, i) in m.items.iter().enumerate() {
            let y = FIRST + idx as i32 * ROW - m.scroll;
            if y + ROW < FIRST || y > h - FOOT {
                continue;
            }
            let active = m.selected == Some(idx);
            if active {
                self.area((cw + 8, y, SIDE - 16, ROW - 2), 0xe3f4ef, 0xe3f4ef, 9, 1)
            }
            let color = accent(&i.kind);
            if !i.points.is_empty() {
                self.text((cw + 13, y, 20, ROW), "→", 16, color, true, true)
            } else {
                self.area((cw + 18, y + 15, 10, 10), color, color, 4, 1)
            }
            self.text(
                (cw + 41, y, 132, ROW),
                &i.label,
                14,
                if active { TEAL } else { INK },
                active,
                false,
            );
            let note = if i.points.is_empty() {
                let n = list(&m.diagram["plan"]["modules"][idx]["parts"]).len();
                if n > 1 {
                    format!("{} 个", n)
                } else {
                    i.detail.clone()
                }
            } else {
                "网络".into()
            };
            self.text((cw + 178, y, 62, ROW), &note, 12, MUTED, false, true);
        }
        if m.max_scroll() > 0 {
            let avail = h - FOOT - FIRST;
            let size = (avail * avail / (m.max_scroll() + avail)).max(20);
            self.area(
                (
                    w - 5,
                    FIRST + m.scroll * (avail - size) / m.max_scroll(),
                    4,
                    size,
                ),
                0xb9cbd4,
                0xb9cbd4,
                4,
                1,
            );
        }
        RestoreDC(self.0, save);
        let f = h - FOOT;
        self.area((0, f, w, FOOT), WHITE, WHITE, 0, 1);
        self.line((0, f), (w, f), HAIR, 1);
        let (flag, col) = if m.pending.is_some() {
            ("处理中", MUTED)
        } else if m.ok {
            ("验证通过", TEAL)
        } else if m.file.as_os_str().is_empty() {
            ("未载入", MUTED)
        } else {
            ("未通过", 0xb13f2b)
        };
        self.text((14, f, 84, FOOT), flag, 14, col, true, true);
        self.text((113, f + 3, w - 210, 23), &m.status, 13, INK, false, false);
        let details = m
            .selected
            .map(|idx| {
                let i = &m.items[idx];
                format!("{}   /   {}", i.label, i.detail)
            })
            .unwrap_or_else(|| s(&m.diagram["stamp"]["project"]).to_owned());
        self.text(
            (113, f + 24, w - 210, 23),
            &details,
            12,
            MUTED,
            false,
            false,
        );
        self.text(
            (w - 91, f, 80, FOOT),
            &format!("{:.0}%", m.scale * 100.),
            14,
            MUTED,
            true,
            true,
        );
    }
}
pub unsafe fn paint(hwnd: HWND, m: &App) {
    let mut ps = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut rect = std::mem::zeroed();
    windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rect);
    let (w, h) = (rect.right, rect.bottom);
    if w > 0 && h > 0 {
        let buf = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let prev = SelectObject(buf, bmp);
        let saved = SaveDC(buf);
        SetMapMode(buf, MM_ANISOTROPIC);
        SetWindowExtEx(buf, 96, 96, null_mut());
        let dpi = (96. * m.dpi) as i32;
        SetViewportExtEx(buf, dpi, dpi, null_mut());
        Pen(buf).draw(m);
        RestoreDC(buf, saved);
        BitBlt(dc, 0, 0, w, h, buf, 0, 0, SRCCOPY);
        SelectObject(buf, prev);
        DeleteObject(bmp);
        DeleteDC(buf);
    }
    EndPaint(hwnd, &ps);
}
