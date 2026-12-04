// Video Studio bản Slint (đủ 4 đợt: thư viện, trình xem, đánh dấu, Claude, Cắt, Phụ đề, Sửa chữ, kịch bản, dự án).
// Dùng chung dữ liệu với app Tauri.
//   video-studio-slint                  mở cửa sổ
//   video-studio-slint --test video     đo trình phát, không mở cửa sổ
// VS_PROJECT=<thư mục> dùng dự án khác (khi thử); VS_SCRIPT=<thư mục> tự chạy kịch bản kiểm tra (xem script.rs).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;
mod claude;
mod cut;
mod edit;
mod engine;
mod film;
mod lemo_thumbs;
mod library;
mod marks;
mod project;
mod script;
mod scripts;
mod shelf;
mod side;
mod sounds;
mod studio;
mod studio_art;
mod studio_media;
mod studio_model;
mod subs;
mod tools;
mod update;

use engine::{Device, Engine};
use library::Entry;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

slint::include_modules!();

fn quiet(program: &str) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

fn config_dir() -> PathBuf {
    if std::env::var_os("VS_PROJECT").is_some() {
        return std::env::var_os("VS_CONFIG_DIR").map_or_else(|| std::env::temp_dir().join("vs-slint-test-config"), PathBuf::from);
    }
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("com.antoree.videostudio")
}

fn project_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("VS_PROJECT") {
        return p.into();
    }
    let fallback = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Documents").join("VideoStudio");
    library::project_from_config(&std::fs::read_to_string(config_dir().join("config.json")).unwrap_or_default(), fallback)
}

// ---------- Ảnh thu nhỏ (một luồng nền chạy ffmpeg, lưu đệm trong thư mục tạm) ----------

fn cache_dir() -> PathBuf {
    std::env::temp_dir().join("vs-slint-thumbs")
}

fn thumb_key(x: &Entry) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (&x.path, x.modified, x.size).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Chuyển một khung của video/ảnh thành PNG cao tối đa `height`.
fn to_png(src: &Path, dst: &Path, height: u32, video: bool) -> bool {
    let run = |seek: &str| {
        let mut c = quiet("ffmpeg");
        c.args(["-v", "error", "-y"]);
        if video {
            c.args(["-ss", seek]);
        }
        c.arg("-i").arg(src).args(["-frames:v", "1", "-vf", &format!("scale=-2:'min({height},ih)'")]).arg(dst);
        c.status().is_ok_and(|s| s.success()) && dst.is_file()
    };
    run("0.4") || (video && run("0"))
}

struct ThumbJob {
    key: String,
    src: PathBuf,
    video: bool,
}

fn thumb_worker() -> (Sender<ThumbJob>, Receiver<(String, Option<PathBuf>)>) {
    let (job_tx, job_rx) = channel::<ThumbJob>();
    let (done_tx, done_rx) = channel();
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(cache_dir());
        for job in job_rx {
            let png = cache_dir().join(format!("{}.png", job.key));
            let ok = png.is_file() || to_png(&job.src, &png, 128, job.video);
            if done_tx.send((job.key, ok.then_some(png))).is_err() {
                return;
            }
        }
    });
    (job_tx, done_rx)
}

// ---------- Trạng thái ----------

#[derive(Clone)]
pub struct Selection {
    root: &'static str, // "library" | "exports"
    rel: String,
}

enum Pending {
    NewFolder(String),
    Rename(&'static str, String),
    Move(String),
    Delete(&'static str, String),
    /// đóng app trong lúc Claude hoặc một công cụ đang chạy
    Quit,
    InstallStt(Selection),
    ImageKey,
    InstallVoice(bool),
    DeleteFilm(String),
    ChangeProject(PathBuf),
    Retranscribe(Selection),
    Update(update::Manifest),
}

enum Background {
    Picked(Vec<PathBuf>),
    Imported(Result<u32, String>, String),
    Loudness(PathBuf, Option<f64>),
    Sample(Result<PathBuf, String>),
    Remixed(Result<String, String>),
    Waves(PathBuf, Vec<sounds::Wave>),
    Tool(tools::Done),
    /// (khoá video, khoá ô, file hình) cho "Sửa chữ"
    PickedImage(String, String, PathBuf),
    Exported(Result<PathBuf, String>),
    ProjectPicked(PathBuf),
    DataMoved(PathBuf, Result<project::Moved, String>),
    Studio(studio::Done),
    Update(update::Done),
}

pub struct State {
    project: PathBuf,
    pub lib: Vec<Entry>,
    pub exports: Vec<Entry>,
    open: BTreeSet<String>,
    folder: String,
    kind: String,
    filter: String,
    pub selected: Option<Selection>,
    pub engine: Option<Engine>,
    device: Device,
    speed: f64,
    pub scenes: Vec<library::Scene>,
    wanted_seek: Option<f64>,
    thumbs: HashMap<String, slint::Image>,
    asked: HashSet<String>,
    thumb_jobs: Sender<ThumbJob>,
    thumb_done: Receiver<(String, Option<PathBuf>)>,
    background: (Sender<Background>, Receiver<Background>),
    pending: Option<Pending>,
    dropped: Vec<PathBuf>,
    dropped_at: Instant,
    reload: bool,
    toast_until: Option<Instant>,
    rows: Rc<VecModel<LibRow>>,
    cards: Rc<VecModel<Card>>,
    pub side: side::SideState,
    tools: tools::ToolState,
    /// kịch bản đang mở ở tab Kịch bản ("" = danh sách)
    script_open: String,
    studio: studio::StudioState,
    /// dự án đã chuẩn bị xong chưa; chưa thì không gửi gì cho Claude
    ready: Result<(), String>,
    /// dòng thông tin của file đang xem, chưa có phần đo âm lượng
    sub_base: String,
}

fn sync<T: Clone + 'static>(model: &VecModel<T>, items: Vec<T>) {
    // cùng số dòng thì cập nhật tại chỗ để danh sách không nhảy về đầu
    if model.row_count() == items.len() {
        items.into_iter().enumerate().for_each(|(i, x)| model.set_row_data(i, x));
    } else {
        model.set_vec(items);
    }
}

impl State {
    fn root(&self, root: &str) -> PathBuf {
        self.project.join(root)
    }

    fn toast(&mut self, app: &App, text: impl Into<SharedString>, bad: bool) {
        app.set_toast(text.into());
        app.set_toast_bad(bad);
        self.toast_until = Some(Instant::now() + Duration::from_secs(if bad { 7 } else { 4 }));
    }

    fn report(&mut self, app: &App, result: Result<(), String>) -> bool {
        match result {
            Ok(()) => true,
            Err(x) => {
                self.toast(app, x, true);
                false
            }
        }
    }

    pub fn load(&mut self, app: &App) {
        self.lib = library::list_library(&self.root("library"));
        self.exports = library::list_exports(&self.root("exports"));
        if !self.lib.iter().any(|x| x.is_dir && x.rel == self.folder) {
            self.folder.clear();
        }
        let gone = self.selected.as_ref().is_some_and(|s| !self.root(s.root).join(&s.rel).is_file());
        if gone {
            self.select(app, None);
        }
        self.render(app);
        self.refresh_marks(app);
        self.render_scripts(app);
    }

    fn thumb(&mut self, x: &Entry) -> Option<slint::Image> {
        if x.kind != "image" && x.kind != "video" {
            return None;
        }
        let key = thumb_key(x);
        if let Some(img) = self.thumbs.get(&key) {
            return Some(img.clone());
        }
        if x.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
            let img = slint::Image::load_from_path(&x.path).ok()?;
            self.thumbs.insert(key, img.clone());
            return Some(img);
        }
        if self.asked.insert(key.clone()) {
            let _ = self.thumb_jobs.send(ThumbJob { key, src: x.path.clone(), video: x.kind == "video" });
        }
        None
    }

    pub fn render(&mut self, app: &App) {
        self.render_tree(app);
        self.render_cards(app);
    }

    fn render_tree(&mut self, app: &App) {
        let lib = std::mem::take(&mut self.lib);
        let flat = !self.filter.trim().is_empty() || self.kind != "all";
        let rows: Vec<LibRow> = library::visible_rows(&lib, &self.open, &self.filter, &self.kind)
            .into_iter()
            .map(|r| {
                let x = &lib[r.index];
                let thumb = self.thumb(x);
                let kind_name = match x.kind {
                    "image" => "Ảnh",
                    "video" => "Video",
                    "audio" => "Âm thanh",
                    _ => "Tệp",
                };
                let sub = if x.is_dir {
                    format!("{} mục", r.children)
                } else if flat {
                    Some(library::parent_of(&x.rel)).filter(|p| !p.is_empty()).unwrap_or("Thư viện").to_string()
                } else {
                    format!("{kind_name} · {}", library::size_text(x.size))
                };
                LibRow {
                    rel: x.rel.as_str().into(),
                    name: x.name.as_str().into(),
                    sub: sub.into(),
                    kind: x.kind.into(),
                    is_dir: x.is_dir,
                    open: self.open.contains(&x.rel),
                    depth: r.depth,
                    has_thumb: thumb.is_some(),
                    thumb: thumb.unwrap_or_default(),
                    selected: self.selected.as_ref().is_some_and(|s| s.root == "library" && s.rel == x.rel),
                    current_folder: x.is_dir && x.rel == self.folder,
                }
            })
            .collect();
        app.set_empty_library(
            if lib.is_empty() {
                "Thư viện đang trống. Thả file vào cửa sổ hoặc bấm nút nhập."
            } else if rows.is_empty() {
                "Không có kết quả."
            } else {
                ""
            }
            .into(),
        );
        sync(&self.rows, rows);
        self.lib = lib;
    }

    fn render_cards(&mut self, app: &App) {
        let list = std::mem::take(&mut self.exports);
        let groups = library::export_groups(&list);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let chosen = self.selected.clone().filter(|s| s.root == "exports");
        let cards: Vec<Card> = groups
            .iter()
            .map(|g| {
                let picked = g.versions.iter().find(|v| chosen.as_ref().is_some_and(|s| s.rel == list[v.index].rel));
                let active = &list[picked.unwrap_or(g.versions.last().expect("nhóm không rỗng")).index];
                let versions: Vec<Chip> = if g.versions.len() > 1 {
                    g.versions.iter().map(|v| Chip { name: list[v.index].name.as_str().into(), label: format!("v{}", v.n).into(), on: list[v.index].rel == active.rel }).collect()
                } else {
                    Vec::new()
                };
                Card {
                    name: active.name.as_str().into(),
                    rel: active.rel.as_str().into(),
                    title: g.base.as_str().into(),
                    sub: format!("{} · {}", library::ago_text(now, active.modified), library::size_text(active.size)).into(),
                    thumb: self.thumb(active).unwrap_or_default(),
                    selected: picked.is_some(),
                    versions: ModelRc::new(VecModel::from(versions)),
                }
            })
            .collect();
        app.set_export_count(
            if list.is_empty() {
                String::new()
            } else if groups.len() == list.len() {
                format!("{} video", groups.len())
            } else {
                format!("{} video · {} bản", groups.len(), list.len())
            }
            .into(),
        );
        sync(&self.cards, cards);
        self.exports = list;
    }

    // ---------- Trình xem ----------
    pub fn select(&mut self, app: &App, selection: Option<Selection>) {
        self.show(app, selection);
        self.refresh_marks(app);
        self.load_sounds(app);
    }

    fn show(&mut self, app: &App, selection: Option<Selection>) {
        self.close_tools(app);
        app.set_can_edit(false);
        self.engine = None;
        self.scenes.clear();
        self.wanted_seek = None;
        self.selected = selection.clone();
        app.set_frame(slint::Image::default());
        app.set_playing(false);
        app.set_position(0.0);
        app.set_scenes(ModelRc::default());
        app.set_scene_index(-1);
        app.set_scene_text("".into());
        app.set_now_sub("".into());
        app.set_can_ask_scenes(false);
        app.set_can_learn(false);
        let Some(sel) = selection else {
            app.set_now_title("Chưa chọn gì".into());
            app.set_view("none".into());
            app.set_view_message("Bấm một clip trong thư viện, hoặc một bản đã dựng ở dưới.".into());
            return;
        };
        let list = if sel.root == "exports" { &self.exports } else { &self.lib };
        let Some(x) = list.iter().find(|x| x.rel == sel.rel).cloned() else { return };
        app.set_now_title(x.name.as_str().into());
        app.set_can_edit(sel.root == "exports");
        app.set_can_learn(sel.root == "library" && x.kind == "video");
        let place = if sel.root == "exports" { "bản đã dựng" } else { "thư viện" };
        let mut sub = format!("{} · {place}", library::size_text(x.size));
        let outcome: Result<&str, String> = match x.kind {
            "video" | "audio" => Engine::open(&x.path, self.device.clone()).and_then(|mut engine| {
                if self.speed != 1.0 {
                    engine.set_speed(self.speed)?;
                }
                let info = engine.info;
                if info.has_video() {
                    sub += &format!(" · {}×{}", info.source.0, info.source.1);
                }
                if !info.has_audio {
                    sub += " · KHÔNG có track tiếng";
                } else if !engine.has_sound_output() {
                    sub += " · máy không có thiết bị phát tiếng";
                }
                app.set_duration(info.duration as f32);
                app.set_time_text(format!("0:00.0 / {}", fmt(info.duration)).into());
                let view = if info.has_video() { "video" } else { "audio" };
                self.engine = Some(engine);
                Ok(view)
            }),
            "image" => load_image(&x).map(|img| {
                app.set_frame(img);
                "image"
            }),
            _ => Err("Không xem trước được loại tệp này.".into()),
        };
        match outcome {
            Ok(view) => app.set_view(view.into()),
            Err(x) => {
                app.set_view("error".into());
                app.set_view_message(x.into());
            }
        }
        app.set_now_sub(sub.as_str().into());
        self.sub_base = sub;
        // đo âm lượng ở luồng nền: có track tiếng mà im lặng thì vẫn phải báo
        if self.engine.as_ref().is_some_and(|e| e.info.has_audio) {
            let (path, tx) = (x.path.clone(), self.background.0.clone());
            std::thread::spawn(move || {
                let db = side::loudness(&path);
                let _ = tx.send(Background::Loudness(path, db));
            });
        }
        if self.engine.is_some() && x.kind == "video" {
            self.scenes = library::load_scenes(&x.path);
            let blocks: Vec<SceneBlock> = self.scenes.iter().map(|s| SceneBlock { label: s.name.as_str().into(), from: s.start as f32, to: s.end as f32 }).collect();
            app.set_scenes(ModelRc::new(VecModel::from(blocks)));
            app.set_can_ask_scenes(sel.root == "exports" && self.scenes.is_empty());
        }
    }

    fn engine_do(&mut self, app: &App, f: impl FnOnce(&mut Engine) -> Result<(), String>) {
        if let Some(e) = self.engine.as_mut() {
            let result = f(e);
            self.report(app, result);
        }
    }

    fn tick(&mut self, app: &App) {
        let Some(e) = self.engine.as_mut() else { return };
        if !e.waiting() {
            if let Some(t) = self.wanted_seek.take() {
                e.stop_segments();
                if let Err(x) = e.seek(t) {
                    app.set_toast(x.into());
                }
            }
        }
        match e.tick() {
            Ok(Some(frame)) => app.set_frame(slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&frame.rgba, e.info.width, e.info.height))),
            Ok(None) => {}
            Err(x) => app.set_toast(x.into()),
        }
        app.set_playing(e.playing);
        let (t, duration) = (e.shown, e.info.duration);
        // đang chờ tua thì giữ nguyên nút kéo ở chỗ người dùng đang kéo tới
        if self.wanted_seek.is_none() && !e.waiting() && (app.get_position() - t as f32).abs() > 0.001 {
            app.set_position(t as f32);
            app.set_time_text(format!("{} / {}", fmt(t), fmt(duration)).into());
        }
        let current = self.scenes.iter().position(|s| t >= s.start - 0.001 && t < s.end - 0.001).map_or(-1, |i| i as i32);
        if current != app.get_scene_index() {
            app.set_scene_index(current);
            let text = usize::try_from(current).ok().and_then(|i| self.scenes.get(i)).map(|s| {
                let tail = if s.text.is_empty() { String::new() } else { format!(" · {}", s.text) };
                format!("Cảnh {}/{} · {} ({} – {}){tail}", current + 1, self.scenes.len(), s.name, fmt(s.start), fmt(s.end))
            });
            app.set_scene_text(text.unwrap_or_default().into());
        }
    }

    // ---------- Việc nền ----------
    fn start_import(&mut self, app: &App, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let (library_dir, dest, tx) = (self.root("library"), self.folder.clone(), self.background.0.clone());
        self.toast(app, "Đang chép vào thư viện…", false);
        std::thread::spawn(move || {
            let result = library::import(&library_dir, &paths, &dest);
            let _ = tx.send(Background::Imported(result, dest));
        });
    }

    fn pick_files(&self, folder: bool) {
        let tx = self.background.0.clone();
        // hộp chọn file chặn luồng gọi nó, nên mở ở luồng riêng để cửa sổ vẫn chạy
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new().set_title(if folder { "Chọn thư mục để nhập" } else { "Chọn file để nhập" });
            let picked = if folder { dialog.pick_folders() } else { dialog.pick_files() };
            if let Some(paths) = picked {
                let _ = tx.send(Background::Picked(paths));
            }
        });
    }

    fn poll(&mut self, app: &App) {
        let mut redraw = false;
        while let Ok((key, png)) = self.thumb_done.try_recv() {
            if let Some(img) = png.and_then(|p| slint::Image::load_from_path(&p).ok()) {
                self.thumbs.insert(key, img);
                redraw = true;
            }
        }
        while let Ok(done) = self.background.1.try_recv() {
            match done {
                Background::Picked(paths) => self.start_import(app, paths),
                Background::Imported(Ok(n), dest) => {
                    let place = if dest.is_empty() { "Thư viện".to_string() } else { dest.clone() };
                    if !dest.is_empty() {
                        self.open.insert(dest);
                    }
                    self.toast(app, format!("Đã nhập {n} file vào {place}"), false);
                    self.load(app);
                }
                Background::Imported(Err(x), _) => {
                    self.toast(app, x, true);
                    self.load(app);
                }
                Background::Loudness(path, db) => self.got_loudness(app, path, db),
                Background::Remixed(result) => self.remixed(app, result),
                Background::Waves(video, waves) => self.got_waves(app, video, waves),
                Background::Tool(done) => self.tool_done(app, done),
                Background::PickedImage(video, key, file) => self.picked_image(video, key, file),
                Background::Exported(result) => self.exported(app, result),
                Background::ProjectPicked(dir) => self.project_picked(app, dir),
                Background::DataMoved(dir, result) => self.data_moved(app, dir, result),
                Background::Studio(done) => self.studio_done(app, done),
                Background::Update(done) => self.update_done(app, done),
                Background::Sample(result) => {
                    app.global::<Side>().set_voice_loading("".into());
                    match result {
                        Ok(path) => self.play_sample(app, &path),
                        Err(x) => self.toast(app, x, true),
                    }
                }
            }
        }
        // Windows báo từng file một khi thả nhiều file: gom lại rồi mới nhập
        if !self.dropped.is_empty() && self.dropped_at.elapsed() > Duration::from_millis(150) {
            let paths = std::mem::take(&mut self.dropped);
            self.start_import(app, paths);
        }
        if std::mem::take(&mut self.reload) {
            self.load(app);
        } else if redraw {
            self.render(app);
        }
        if self.toast_until.is_some_and(|t| Instant::now() > t) {
            self.toast_until = None;
            app.set_toast("".into());
        }
    }

    // ---------- Hộp thoại ----------
    fn ask(&mut self, app: &App, pending: Pending, kind: &str, title: String, message: &str, value: &str, ok: &str) {
        self.pending = Some(pending);
        app.set_dialog_secret(false);
        app.set_dialog_title(title.into());
        app.set_dialog_message(message.into());
        app.set_dialog_value(value.into());
        app.set_dialog_ok(ok.into());
        app.set_dialog(kind.into());
    }

    fn row_action(&mut self, app: &App, action: &str, rel: String) {
        let Some(x) = self.lib.iter().find(|x| x.rel == rel).cloned() else { return };
        match action {
            "rename" => self.ask(app, Pending::Rename("library", rel), "text", format!("Đổi tên \"{}\"", x.name), "", &x.name, "Đổi tên"),
            "delete" => self.ask(app, Pending::Delete("library", rel), "confirm", format!("Xoá \"{}\"?", x.name), "Mục này được chuyển vào Thùng rác của Windows, khôi phục lại được.", "", "Xoá"),
            "move" => {
                let mut folders = vec![LibRow { rel: "".into(), name: "Thư viện (gốc)".into(), ..Default::default() }];
                let inside = |r: &str| x.is_dir && (r == x.rel || r.starts_with(&format!("{}/", x.rel)));
                folders.extend(self.lib.iter().filter(|d| d.is_dir && !inside(&d.rel)).map(|d| LibRow { rel: d.rel.as_str().into(), name: d.name.as_str().into(), depth: d.rel.matches('/').count() as i32 + 1, ..Default::default() }));
                app.set_folders(ModelRc::new(VecModel::from(folders)));
                self.ask(app, Pending::Move(rel), "pick", format!("Chuyển \"{}\" tới", x.name), "", "", "");
            }
            _ => {}
        }
    }

    fn dialog_done(&mut self, app: &App, ok: bool, value: String) {
        app.set_dialog("".into());
        app.set_dialog_value("".into()); // không giữ lại API key trong giao diện
        let Some(pending) = self.pending.take() else { return };
        if !ok || self.exports_locked(app, &pending) {
            return;
        }
        let library_dir = self.root("library");
        // đang xem đúng thứ sắp đổi thì đóng trình xem trước, để ffmpeg nhả file
        let touched = match &pending {
            Pending::Rename(root, rel) | Pending::Delete(root, rel) => Some((*root, rel.clone())),
            Pending::Move(rel) => Some(("library", rel.clone())),
            Pending::NewFolder(_) | Pending::Quit | Pending::InstallStt(_) | Pending::Retranscribe(_) | Pending::ImageKey | Pending::ChangeProject(_) | Pending::InstallVoice(_) | Pending::DeleteFilm(_) | Pending::Update(_) => None,
        };
        if let Some((root, rel)) = touched {
            if self.selected.as_ref().is_some_and(|s| s.root == root && (s.rel == rel || s.rel.starts_with(&format!("{rel}/")))) {
                self.select(app, None);
            }
        }
        let result = match pending {
            Pending::NewFolder(parent) => library::make_folder(&library_dir, &parent, &value).map(|()| {
                self.open.insert(parent);
            }),
            Pending::Rename(root, rel) => library::rename(&self.root(root), &rel, &value),
            Pending::Move(rel) => library::move_to(&library_dir, &rel, &value),
            Pending::Delete(root, rel) => library::delete(&self.root(root), &rel),
            Pending::InstallStt(sel) => return self.install_stt(app, sel),
            Pending::ImageKey => return self.save_image_key(app, &value),
            Pending::InstallVoice(then_export) => return self.install_voice(app, then_export),
            Pending::DeleteFilm(name) => return self.delete_film(app, &name),
            Pending::ChangeProject(dir) => return self.change_project(app, dir, &value),
            Pending::Retranscribe(sel) => return self.retranscribe(app, sel),
            Pending::Update(m) => return self.install_update(app, m),
            Pending::Quit => {
                self.quit_claude();
                let _ = slint::quit_event_loop();
                return;
            }
        };
        self.report(app, result);
        self.load(app);
    }
}

fn fmt(t: f64) -> String {
    format!("{}:{:04.1}", (t / 60.0) as u64, t % 60.0)
}

fn load_image(x: &Entry) -> Result<slint::Image, String> {
    if let Ok(img) = slint::Image::load_from_path(&x.path) {
        return Ok(img);
    }
    // định dạng Slint không đọc được (webp, gif…): nhờ ffmpeg đổi sang PNG
    let png = cache_dir().join(format!("{}-full.png", thumb_key(x)));
    let _ = std::fs::create_dir_all(cache_dir());
    if png.is_file() || to_png(&x.path, &png, 1920, false) {
        return slint::Image::load_from_path(&png).map_err(|_| "Không mở được ảnh này.".into());
    }
    Err("Không mở được ảnh này.".into())
}

fn window() -> Result<(), Box<dyn std::error::Error>> {
    slint::BackendSelector::new().backend_name("winit".into()).select()?;
    let app = App::new()?;
    let (thumb_jobs, thumb_done) = thumb_worker();
    let project = project_dir();
    // chuẩn bị được thì ghi quy tắc và script vào dự án; không được thì vẫn mở app để xem và đổi dự án
    let ready = shelf::prepare(&project);
    app.set_project(project.display().to_string().into());
    app.set_test_mode(std::env::var_os("VS_PROJECT").is_some());
    // kịch bản cũ bấm theo vị trí trên tab Video; bình thường thì mở thẳng Studio
    let scripted = std::env::var_os("VS_SCRIPT").is_some() && std::env::var("VS_SCRIPT_ONLY").map_or(true, |v| v != "studio");
    // một giao diện: mở vào màn video (thư viện + Claude); phim hoạt hình mở trình sửa khi bấm vào
    let _ = scripted;
    app.set_mode("video".into());
    let side = side::SideState::new(&project);
    let studio_state = studio::StudioState::new(&project);
    let state = Rc::new(RefCell::new(State {
        side,
        tools: tools::ToolState::new(),
        script_open: String::new(),
        studio: studio_state,
        ready,
        sub_base: String::new(),
        project,
        lib: Vec::new(),
        exports: Vec::new(),
        open: BTreeSet::new(),
        folder: String::new(),
        kind: "all".into(),
        filter: String::new(),
        selected: None,
        engine: None,
        device: engine::open_device(),
        speed: 1.0,
        scenes: Vec::new(),
        wanted_seek: None,
        thumbs: HashMap::new(),
        asked: HashSet::new(),
        thumb_jobs,
        thumb_done,
        background: channel(),
        pending: None,
        dropped: Vec::new(),
        dropped_at: Instant::now(),
        reload: false,
        toast_until: None,
        rows: Rc::new(VecModel::default()),
        cards: Rc::new(VecModel::default()),
    }));
    {
        let mut st = state.borrow_mut();
        app.set_rows(ModelRc::from(st.rows.clone()));
        app.set_cards(ModelRc::from(st.cards.clone()));
        st.init_side(&app);
        st.init_tools(&app);
        st.init_studio(&app);
        st.select(&app, None);
        st.load(&app);
        st.load_studio(&app);
        if let Err(x) = st.ready.clone() {
            st.toast(&app, x, true);
        }
    }

    // nối callback của giao diện vào State
    macro_rules! on {
        ($setter:ident, |$st:ident, $app:ident $(, $arg:ident)*| $body:block) => {{
            let (state, weak) = (state.clone(), app.as_weak());
            app.$setter(move |$($arg),*| {
                if let Some($app) = weak.upgrade() {
                    let $st = &mut *state.borrow_mut();
                    $body
                }
            });
        }};
    }
    on!(on_refresh, |st, app| { st.load(&app) });
    on!(on_open_project, |st, app| {
        if Command::new("explorer").arg(&st.project).spawn().is_err() {
            st.toast(&app, "Không mở được thư mục.", true);
        }
    });
    on!(on_import_files, |st, _app| { st.pick_files(false) });
    on!(on_import_folder, |st, _app| { st.pick_files(true) });
    on!(on_new_folder, |st, app| {
        let parent = st.folder.clone();
        let place = if parent.is_empty() { "Thư viện".to_string() } else { parent.clone() };
        st.ask(&app, Pending::NewFolder(parent), "text", format!("Thư mục mới trong {place}"), "", "", "Tạo");
    });
    on!(on_search_changed, |st, app, text| {
        st.filter = text.to_string();
        st.render_tree(&app);
    });
    on!(on_kind_picked, |st, app, kind| {
        st.kind = kind.to_string();
        app.set_kind(kind);
        st.render_tree(&app);
    });
    on!(on_row_clicked, |st, app, rel| {
        let rel = rel.to_string();
        let Some(is_dir) = st.lib.iter().find(|x| x.rel == rel).map(|x| x.is_dir) else { return };
        if is_dir {
            if !st.open.remove(&rel) {
                st.open.insert(rel.clone());
            }
            st.folder = rel;
        } else {
            st.select(&app, Some(Selection { root: "library", rel }));
        }
        st.render(&app);
    });
    on!(on_row_action, |st, app, action, rel| { st.row_action(&app, &action, rel.to_string()) });
    on!(on_card_clicked, |st, app, name| {
        st.select(&app, Some(Selection { root: "exports", rel: name.to_string() }));
        st.render(&app);
    });
    on!(on_card_delete, |st, app, name| {
        st.ask(&app, Pending::Delete("exports", name.to_string()), "confirm", format!("Xoá \"{name}\"?"), "Video được chuyển vào Thùng rác của Windows.", "", "Xoá");
    });
    on!(on_toggle, |st, app| { st.toggle_play(&app) });
    on!(on_step, |st, app, dir| {
        st.engine_do(&app, |e| {
            e.stop_segments();
            e.step(dir)
        })
    });
    on!(on_nudge, |st, app, seconds| {
        st.engine_do(&app, |e| {
            e.stop_segments();
            e.set_playing(false)?;
            e.seek(e.shown + seconds as f64)
        })
    });
    on!(on_seek, |st, _app, t| { st.wanted_seek = Some(t as f64) });
    on!(on_speed, |st, app, label| {
        st.speed = label.trim_end_matches('×').parse().unwrap_or(1.0);
        let speed = st.speed;
        st.engine_do(&app, |e| e.set_speed(speed))
    });
    on!(on_scene_clicked, |st, app, index| {
        if let Some(start) = usize::try_from(index).ok().and_then(|i| st.scenes.get(i)).map(|s| s.start) {
            st.engine_do(&app, |e| {
                e.stop_segments();
                e.set_playing(false)?;
                e.seek(start + 0.001)
            })
        }
    });
    on!(on_dialog_done, |st, app, ok, value| { st.dialog_done(&app, ok, value.to_string()) });

    // cột phải
    macro_rules! on_side {
        ($setter:ident, |$st:ident, $app:ident $(, $arg:ident)*| $body:block) => {{
            let (state, weak) = (state.clone(), app.as_weak());
            app.global::<Side>().$setter(move |$($arg),*| {
                if let Some($app) = weak.upgrade() {
                    let $st = &mut *state.borrow_mut();
                    $body
                }
            });
        }};
    }
    on_side!(on_add_mark, |st, app| { st.add_mark(&app) });
    on_side!(on_mark_seek, |st, app, id| { st.mark_seek(&app, &id) });
    on_side!(on_mark_note, |st, app, id, note| { st.mark_note(&app, &id, &note) });
    on_side!(on_mark_done, |st, app, id| { st.mark_done(&app, &id) });
    on_side!(on_mark_delete, |st, app, id| { st.mark_delete(&app, &id) });
    on_side!(on_send_marks, |st, app| { st.send_marks(&app) });
    on_side!(on_send, |st, app| { st.send_box(&app) });
    on_side!(on_stop, |st, _app| { st.stop_claude() });
    on_side!(on_new_chat, |st, app| { st.new_chat(&app) });
    on_side!(on_pick_voice, |st, app, name| { st.pick_voice(&app, name.to_string()) });
    on_side!(on_play_voice, |st, app, name| { st.play_voice(&app, name.to_string()) });
    on_side!(on_pick_ratio, |st, app, ratio| { st.pick_ratio(&app, ratio.to_string()) });
    on_side!(on_ask_scenes, |st, app| { st.ask_scenes(&app) });
    on_side!(on_sound_toggle, |st, app, i| { st.sound_toggle(&app, i) });
    on_side!(on_sound_play, |st, app, i| { st.sound_play(&app, i) });
    on_side!(on_sound_seek, |st, app, i| { st.sound_seek(&app, i) });
    on_side!(on_sounds_export, |st, app| { st.sounds_export(&app) });
    on_side!(on_sounds_ask, |st, app| { st.sounds_ask(&app) });

    on!(on_image_key, |st, app| { st.ask_image_key(&app) });
    on!(on_change_project, |st, app| { st.pick_project(&app) });
    app.set_can_update(update::configured());
    on!(on_update_app, |st, app| { st.check_update(&app) });
    macro_rules! on_script {
        ($setter:ident, |$st:ident, $app:ident $(, $arg:ident)*| $body:block) => {{
            let (state, weak) = (state.clone(), app.as_weak());
            app.global::<Scripts>().$setter(move |$($arg),*| {
                if let Some($app) = weak.upgrade() {
                    let $st = &mut *state.borrow_mut();
                    $body
                }
            });
        }};
    }
    on_script!(on_load, |st, app| { st.render_scripts(&app) });
    on_script!(on_open, |st, app, name| { st.open_script(&app, name.to_string()) });
    on_script!(on_back, |st, app| { st.script_back(&app) });
    on_script!(on_create, |st, app| { st.create_from_script(&app) });
    on_script!(on_redo, |st, app| { st.redo_script(&app) });

    // Studio hoạt hình
    macro_rules! on_studio {
        ($setter:ident, |$st:ident, $app:ident $(, $arg:ident)*| $body:block) => {{
            let (state, weak) = (state.clone(), app.as_weak());
            app.global::<Studio>().$setter(move |$($arg),*| {
                if let Some($app) = weak.upgrade() {
                    // thao tác giao diện có thể gọi lồng nhau khi một ô nhập mất tiêu điểm
                    if let Ok(mut guard) = state.try_borrow_mut() {
                        let $st = &mut *guard;
                        $body
                    }
                }
            });
        }};
    }
    on_studio!(on_lib_open, |st, app, tab| { st.open_library(&app, &tab) });
    on_studio!(on_lib_pick, |st, app, id| { st.lib_pick(&app, &id) });
    on_studio!(on_film_open, |st, app, name| { st.open_film(&app, &name) });
    on_studio!(on_project_toggle, |st, app, name| { st.toggle_project(&app, &name) });
    on_studio!(on_film_new, |st, app| { st.new_film(&app, studio_model::Film::default()) });
    on_studio!(on_film_sample, |st, app| { st.new_film(&app, studio_model::sample()) });
    on_studio!(on_film_delete, |st, app, name| { st.ask_delete_film(&app, name.to_string()) });
    on_studio!(on_claude_write, |st, app| { st.claude_write_film(&app) });
    on_studio!(on_outline_cancel, |st, app| { st.outline_cancel(&app) });
    on_studio!(on_lemo_clear, |st, app| { st.lemo_clear(&app) });
    on_studio!(on_lemo_open, |st, app| { st.lemo_open(&app) });
    on_studio!(on_lemo_choose, |st, app, slug| { st.lemo_choose(&app, &slug) });
    on_studio!(on_show_editor, |_st, app| { app.set_mode("studio".into()) });
    on_studio!(on_claude_stop, |st, _app| { st.stop_claude() });
    on_studio!(on_canvas_down, |st, app, x, y| { st.canvas_down(&app, x, y) });
    on_studio!(on_canvas_move, |st, _app, x, y| { st.canvas_move(x, y) });
    on_studio!(on_canvas_up, |st, app| { st.canvas_up(&app) });
    on_studio!(on_toggle_play, |st, app| { st.studio_toggle(&app) });
    on_studio!(on_to_start, |st, app| { st.studio_seek(&app, 0.0) });
    on_studio!(on_jump_scene, |st, app, dir| { st.jump_scene(&app, dir) });
    on_studio!(on_step, |st, app, dir| {
        let t = st.studio_time() + dir as f64 / studio_media::FPS;
        st.studio_seek(&app, t)
    });
    on_studio!(on_seek, |st, app, t| { st.studio_seek(&app, t as f64) });
    on_studio!(on_speed, |st, app, label| { st.studio_speed(&app, &label) });
    on_studio!(on_set_loop, |st, app, on| { st.studio_loop(&app, on) });
    on_studio!(on_set_subtitles, |st, app, on| { st.studio_subtitles(&app, on) });
    on_studio!(on_block_down, |st, app, id| {
        st.studio_pause(&app);
        st.select_item(&app, id as u32)
    });
    on_studio!(on_block_drag, |st, app, id, resize, seconds| { st.block_drag(&app, id as u32, resize, seconds as f64) });
    on_studio!(on_scene_down, |st, app, index| { st.scene_down(&app, index as usize) });
    on_studio!(on_scene_drag, |st, app, index, seconds| { st.scene_drag(&app, index as usize, seconds as f64) });
    on_studio!(on_zoom_changed, |st, app| { st.render_ruler(&app) });
    on_studio!(on_undo, |st, app| { st.studio_undo(&app, false) });
    on_studio!(on_redo, |st, app| { st.studio_undo(&app, true) });
    on_studio!(on_split, |st, app| { st.studio_split(&app) });
    on_studio!(on_duplicate, |st, app| { st.studio_duplicate(&app) });
    on_studio!(on_delete, |st, app| { st.studio_delete(&app) });
    on_studio!(on_add_scene, |st, app| { st.studio_add_scene(&app) });
    on_studio!(on_move_scene, |st, app, dir| { st.studio_move_scene(&app, dir) });
    on_studio!(on_prop_set, |st, app, key, value| { st.prop_set(&app, &key, &value) });
    on_studio!(on_prop_button, |st, app, key| { st.prop_button(&app, &key) });
    on_studio!(on_notes_set, |st, _app, text| { st.studio_notes(&text) });
    on_studio!(on_make_voices, |st, app| { st.studio_voices(&app) });
    on_studio!(on_export_video, |st, app| { st.studio_export(&app) });
    on_studio!(on_save_frame, |st, app| { st.studio_save_frame(&app) });

    // công cụ: Cắt, Phụ đề, Sửa chữ
    macro_rules! on_tool {
        ($setter:ident, |$st:ident, $app:ident $(, $arg:ident)*| $body:block) => {{
            let (state, weak) = (state.clone(), app.as_weak());
            app.global::<Tools>().$setter(move |$($arg),*| {
                if let Some($app) = weak.upgrade() {
                    let $st = &mut *state.borrow_mut();
                    $body
                }
            });
        }};
    }
    on_tool!(on_toggle_cut, |st, app| { st.toggle_cut(&app) });
    on_tool!(on_open_subs, |st, app| { st.open_subs(&app) });
    on_tool!(on_open_edit, |st, app| { st.open_edit(&app) });
    on_tool!(on_open_learn, |st, app| { st.open_learn(&app) });
    on_tool!(on_export_file, |st, _app| { st.export_file() });
    on_tool!(on_cut_click, |st, app, at| { st.cut_click(&app, at) });
    on_tool!(on_cut_split, |st, app| { st.cut_split(&app) });
    on_tool!(on_cut_delete, |st, app| { st.cut_delete(&app) });
    on_tool!(on_cut_shift, |st, app, dir| { st.cut_shift(&app, dir) });
    on_tool!(on_cut_undo, |st, app| { st.cut_undo(&app) });
    on_tool!(on_cut_silence, |st, app, duration, noise| { st.cut_silence(&app, duration, noise) });
    on_tool!(on_cut_play, |st, app| { st.cut_play(&app) });
    on_tool!(on_cut_export, |st, app| { st.cut_export(&app) });
    on_tool!(on_row_edit, |st, _app, i, value| { st.row_edit(i as usize, &value) });
    on_tool!(on_row_head, |st, app, i| { st.row_head(&app, i as usize) });
    on_tool!(on_row_pick, |st, _app, i| { st.row_pick(i as usize) });
    on_tool!(on_panel_extra, |st, app| { st.panel_extra(&app) });
    on_tool!(on_panel_vtt, |st, app| { st.panel_vtt(&app) });
    on_tool!(on_panel_close, |st, app| { st.close_panel(&app) });
    on_tool!(on_panel_ok, |st, app| { st.panel_ok(&app) });

    {
        let (state, weak) = (state.clone(), app.as_weak());
        app.window().on_close_requested(move || {
            if let (Some(app), Ok(mut st)) = (weak.upgrade(), state.try_borrow_mut()) {
                if st.side.run.is_some() {
                    st.ask(&app, Pending::Quit, "confirm", "Claude đang làm việc, vẫn đóng app?".into(), "Đóng bây giờ sẽ dừng Claude. Video đã dựng trước đó được giữ nguyên.", "", "Dừng và đóng");
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
                if let Some((job, _)) = st.tools.job.clone() {
                    let message = format!("{job} Đóng bây giờ thì file kết quả có thể dở dang hoặc việc chạy tiếp ngầm. Video gốc không bị đụng.");
                    st.ask(&app, Pending::Quit, "confirm", "Đang làm dở, vẫn đóng app?".into(), &message, "", "Vẫn đóng");
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
            }
            if let (Some(app), Ok(mut st)) = (weak.upgrade(), state.try_borrow_mut()) {
                st.flush_studio(&app);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }

    {
        let (state, weak) = (state.clone(), app.as_weak());
        app.window().on_winit_window_event(move |_, event| {
            use winit::event::WindowEvent as W;
            if let (Some(app), Ok(mut st)) = (weak.upgrade(), state.try_borrow_mut()) {
                match event {
                    W::HoveredFile(_) => {
                        let place = if st.folder.is_empty() { "Thư viện (gốc)".to_string() } else { st.folder.clone() };
                        app.set_drop_target(format!("Vào: {place}").into());
                        app.set_drop_active(true);
                    }
                    W::HoveredFileCancelled => app.set_drop_active(false),
                    W::DroppedFile(path) => {
                        app.set_drop_active(false);
                        st.dropped.push(path.clone());
                        st.dropped_at = Instant::now();
                    }
                    W::Focused(on) => {
                        // chuyển sang cửa sổ khác giữa lúc kéo thả: tắt lớp phủ; quay lại thì đọc lại thư mục
                        app.set_drop_active(false);
                        st.reload |= *on;
                    }
                    _ => {}
                }
            }
            EventResult::Propagate
        });
    }

    let timer = slint::Timer::default();
    {
        let (state, weak) = (state.clone(), app.as_weak());
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(4), move || {
            if let (Some(app), Ok(mut st)) = (weak.upgrade(), state.try_borrow_mut()) {
                st.poll(&app);
                st.tick(&app);
                st.tick_side(&app);
                st.tick_tools(&app);
                st.tick_studio(&app);
            }
        });
    }
    let _script = std::env::var_os("VS_SCRIPT").map(|out| script::start(&app, state.clone(), out.into()));
    app.run()?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    studio_media::use_pack();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--test") {
        let path = args.get(1).ok_or("Cần đường dẫn video")?;
        return bench::test(PathBuf::from(path)).map_err(Into::into);
    }
    update::cleanup();
    window()
}
