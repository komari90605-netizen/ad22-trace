use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    thread,
};
pub fn root() -> PathBuf {
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    if dir.join("src/desktop.js").is_file() {
        dir
    } else {
        if dir
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|v| v == "target")
        {
            dir.join("../..")
        } else {
            dir
        }
    }
}
#[derive(Default)]
struct Worker(Option<(Child, BufReader<ChildStdout>)>);

impl Worker {
    fn request(&mut self, dir: &Path, request: Value) -> Result<Value, String> {
        // Take ownership until we receive a complete reply. A broken pipe is
        // discarded and the next user action starts with an empty cache.
        let (mut child, mut reader) = if let Some(pair) = self.0.take() {
            pair
        } else {
            let node = dir.join("runtime/node.exe");
            let exe = if node.exists() {
                node
            } else {
                PathBuf::from("node.exe")
            };
            let mut child = Command::new(exe)
                .arg(dir.join("src/desktop.js"))
                .current_dir(dir)
                .creation_flags(0x08000000)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("请检查运行时和部署目录 · {e}"))?;
            let reader = BufReader::new(child.stdout.take().unwrap());
            (child, reader)
        };
        let mut line = String::new();
        writeln!(child.stdin.as_mut().unwrap(), "{request}").map_err(|e| e.to_string())?;
        if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("定位进程已退出，请重试".into());
        }
        let data: Value =
            serde_json::from_str(&line).map_err(|e| format!("无法读取返回值 · {e}"))?;
        self.0 = Some((child, reader));
        if let Some(msg) = data["error"].as_str() {
            Err(msg.into())
        } else {
            Ok(data)
        }
    }
}
pub fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
pub fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn refs(v: &Value) -> String {
    let a = if list(&v["refs"]).is_empty() {
        &v["labels"]
    } else {
        &v["refs"]
    };
    list(a).iter().map(s).collect::<Vec<_>>().join(", ")
}
pub type Pt = (f64, f64);
pub type Rect = (i32, i32, i32, i32);
pub fn contains((x, y, w, h): Rect, (a, b): (i32, i32)) -> bool {
    a >= x && a < x + w && b >= y && b < y + h
}
pub fn distance((x, y): Pt, (a, b): Pt, (c, d): Pt) -> f64 {
    let (u, v) = (c - a, d - b);
    let t = (((x - a) * u + (y - b) * v) / (u * u + v * v).max(1e-8)).clamp(0., 1.);
    (x - a - u * t).hypot(y - b - v * t)
}
pub struct Item {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub kind: String,
    pub area: (Pt, Pt),
    pub points: Vec<Pt>,
    pub direction: String,
}
impl Item {
    fn new(m: &Value, geo: &Value) -> Self {
        let id = s(&m["id"]);
        let g = &geo[id];
        let n = |p: &Value| p.as_f64().unwrap_or_default();
        let (x, y) = (n(&g["x"]), n(&g["y"]));
        let points: Vec<_> = list(&g["points"])
            .iter()
            .map(|p| (n(&p["x"]), n(&p["y"])))
            .collect();
        let mut area = ((x, y), (x + n(&g["width"]), y + n(&g["height"])));
        if !points.is_empty() {
            area = bounds(points.iter().copied())
        }
        let detail = if points.is_empty() {
            list(&m["parts"])
                .iter()
                .map(|p| s(&p["ref"]))
                .collect::<Vec<_>>()
                .join(" · ")
        } else {
            s(&m["net"]).to_owned()
        };
        Self {
            id: id.into(),
            label: s(&m["label"]).into(),
            detail,
            kind: s(&m["kind"]).into(),
            area,
            points,
            direction: s(&m["direction"]).into(),
        }
    }
    pub fn center(&self) -> Pt {
        let ((a, b), (c, d)) = self.area;
        ((a + c) / 2., (b + d) / 2.)
    }
}
fn bounds(it: impl Iterator<Item = Pt>) -> (Pt, Pt) {
    it.fold(
        (
            (f64::INFINITY, f64::INFINITY),
            (f64::NEG_INFINITY, f64::NEG_INFINITY),
        ),
        |((a, b), (c, d)), (x, y)| ((a.min(x), b.min(y)), (c.max(x), d.max(y))),
    )
}
pub const TOP: i32 = 68;
pub const FOOT: i32 = 52;
pub const SIDE: i32 = 256;
pub const ROW: i32 = 40;
pub const FIRST: i32 = 139;

#[derive(Clone, Copy, PartialEq)]
pub enum PanButton {
    Left,
    Right,
}

#[derive(Default)]
pub struct App {
    pub demo: bool,
    pub file: PathBuf,
    pub diagram: Value,
    pub items: Vec<Item>,
    pub modules: usize,
    pub selected: Option<usize>,
    pub status: String,
    pub ok: bool,
    pub pending: Option<Receiver<Result<Value, String>>>,
    worker: Arc<Mutex<Worker>>,
    pub action: String,
    pub scale: f64,
    pub origin: Pt,
    pub width: i32,
    pub height: i32,
    pub scroll: i32,
    pub drag: Option<(PanButton, i32, i32)>,
    pub dpi: f64,
    pub fitted: bool,
}
impl App {
    pub fn pan_to(&mut self, x: i32, y: i32) {
        if let Some((button, a, b)) = self.drag {
            if (x, y) != (a, b) {
                self.origin.0 += (x - a) as f64;
                self.origin.1 += (y - b) as f64;
                self.drag = Some((button, x, y));
                self.fitted = false;
            }
        }
    }
    pub fn width(&self) -> i32 {
        self.width - SIDE
    }
    pub fn map(&self, (x, y): Pt) -> (i32, i32) {
        let k = |n: f64| n.round().clamp(-1e7, 1e7) as i32;
        (
            k(x * self.scale + self.origin.0),
            k(y * self.scale + self.origin.1),
        )
    }
    pub fn focus(&mut self, (x, y): Pt) {
        self.origin = (
            self.width() as f64 / 2. - x * self.scale,
            (self.height + TOP - FOOT) as f64 / 2. - y * self.scale,
        )
    }
    pub fn fit(&mut self) {
        self.fitted = true;
        if self.items.is_empty() {
            self.scale = 1.;
            return;
        }
        let ((a, b), (c, d)) = bounds(self.items.iter().flat_map(|i| [i.area.0, i.area.1]));
        self.scale = (((self.width() - 64) as f64 / (c - a))
            .min((self.height - TOP - FOOT - 64) as f64 / (d - b)))
        .clamp(1e-10, 1.35);
        self.focus(((a + c) / 2., (b + d) / 2.));
    }
    pub fn zoom(&mut self, (x, y): (i32, i32), factor: f64) {
        self.fitted = false;
        let next = (self.scale * factor).clamp(1e-10, 5.);
        let r = next / self.scale;
        self.origin = (
            x as f64 + (self.origin.0 - x as f64) * r,
            y as f64 + (self.origin.1 - y as f64) * r,
        );
        self.scale = next;
    }
    pub fn max_scroll(&self) -> i32 {
        (self.items.len() as i32 * ROW - (self.height - FOOT - FIRST)).max(0)
    }
    pub fn label_box(&self, i: &Item) -> Rect {
        let pts = i
            .points
            .windows(2)
            .max_by(|a, b| {
                let len = |p: &[Pt]| (p[0].0 - p[1].0).abs() + (p[0].1 - p[1].1).abs();
                len(a).total_cmp(&len(b))
            })
            .unwrap();
        let (x, y) = self.map(((pts[0].0 + pts[1].0) / 2., (pts[0].1 + pts[1].1) / 2.));
        let w = ((i
            .label
            .chars()
            .map(|c| if c.is_ascii() { 8 } else { 15 })
            .sum::<i32>() as f64
            * self.scale.clamp(0.78, 1.35)) as i32
            + 16)
            .min(290);
        (x - w / 2, y - 11, w, 22)
    }
    pub fn hit(&self, p: (i32, i32)) -> Option<usize> {
        let (x, y) = p;
        if y < TOP || y >= self.height - FOOT {
            return None;
        }
        if x >= self.width() {
            let idx = ((y - FIRST + self.scroll) / ROW) as usize;
            return (y >= FIRST && idx < self.items.len()).then_some(idx);
        }
        let q = (
            (x as f64 - self.origin.0) / self.scale,
            (y as f64 - self.origin.1) / self.scale,
        );
        self.items
            .iter()
            .rposition(|i| {
                i.points.is_empty()
                    && q.0 >= i.area.0 .0
                    && q.0 <= i.area.1 .0
                    && q.1 >= i.area.0 .1
                    && q.1 <= i.area.1 .1
            })
            .or_else(|| {
                self.items
                    .iter()
                    .rposition(|i| !i.points.is_empty() && contains(self.label_box(i), p))
            })
            .or_else(|| {
                self.items.iter().rposition(|i| {
                    i.points
                        .windows(2)
                        .any(|w| distance(q, w[0], w[1]) * self.scale <= 6.)
                })
            })
    }
    pub fn start(&mut self, action: &str, sheet: &str) {
        if self.pending.is_some() {
            return;
        }
        if action != "clear" && self.file.as_os_str().is_empty() {
            return;
        }
        let id = self.selected.map(|n| &self.items[n].id);
        if action == "locate" && id.is_none() {
            return;
        }
        let req = json!({"action":action,"demo":self.demo,"file":self.file,"revision":self.diagram["revision"],"id":id,"sheet":sheet});
        self.action = action.into();
        self.status = match action {
            "open" => "正在核对器件和网络…",
            "clear" => "正在清除高亮…",
            _ => "正在定位…",
        }
        .into();
        if action == "open" {
            self.items.clear();
            self.diagram = Value::Null;
            self.modules = 0;
            self.selected = None;
            self.scroll = 0;
            self.ok = false
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let worker = self.worker.clone();
        thread::spawn(move || {
            let _ = tx.send(worker.lock().unwrap().request(&root(), req));
        });
    }
    pub fn complete(&mut self, result: Result<Value, String>) -> Option<Value> {
        self.pending = None;
        let v = match result {
            Ok(v) => v,
            Err(e) => {
                if self.action != "clear" {
                    self.ok = false
                }
                self.status = e;
                return None;
            }
        };
        if self.action == "open" {
            let plan = &v["plan"];
            let ms = list(&plan["modules"]);
            self.modules = ms.len();
            self.items = ms
                .iter()
                .chain(list(&plan["links"]))
                .map(|m| Item::new(m, &v["geometry"]))
                .collect();
            self.ok = v["verified"] == true;
            self.status = if self.ok {
                "双击模块或连线定位   ·   按住右键平移画布   ·   滚轮缩放".into()
            } else {
                s(&v["reason"]).into()
            };
            self.diagram = v;
            self.fit()
        } else if self.action == "clear" {
            self.status = "高亮已清除".into()
        } else {
            self.ok = true;
            if v["choices"].is_array() {
                self.status = "请选择原理图".into();
                return Some(v);
            }
            self.status = format!(
                "{}  ·  {}  /  {}",
                if self.demo {
                    "模拟定位"
                } else {
                    "AD 已高亮"
                },
                s(&v["sheet"]),
                refs(&v)
            )
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_zoom_and_choices() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"));
        let file = base.join("examples/Aurora.drawio");
        let mut worker = Worker::default();
        let d = worker
            .request(base, json!({"action":"open","file":file,"demo":true}))
            .unwrap();
        let pid = worker.0.as_ref().unwrap().0.id();
        let mut app = App {
            width: 1380,
            height: 750,
            action: "open".into(),
            ..App::default()
        };
        app.complete(Ok(d));
        assert!(app.ok);
        assert_eq!(app.items.len(), 11);
        let p = app.map(app.items[0].center());
        assert_eq!(app.hit(p), Some(0));
        app.zoom(p, 1.4);
        assert_eq!(app.hit(p), Some(0));
        app.fit();
        let (x, y, w, h) = app.label_box(&app.items[7]);
        assert_eq!(app.hit((x + w / 2, y + h / 2)), Some(7));
        let req = json!({"action":"locate","file":file,"demo":true,"id":"rail","revision":app.diagram["revision"]});
        assert_eq!(
            list(&worker.request(base, req).unwrap()["choices"]).len(),
            2
        );
        assert_eq!(pid, worker.0.as_ref().unwrap().0.id());
    }
}
