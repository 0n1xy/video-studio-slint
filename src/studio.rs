// Phần "Studio hoạt hình" của State: nối dữ liệu phim với giao diện, phát thử, giọng đọc, xuất, nhờ Claude viết.
use crate::engine::Engine;
use crate::studio_art::{self, ACTIONS, BACKGROUNDS, EXPRESSIONS, Mouths, Renderer};
use crate::studio_media::{self as media, FPS, Voiced};
use crate::studio_model::{self as model, Film, History, Item, Kind};
use crate::{App, Background, Block, FilmCard, LibCard, Mark, Pending, PropRow, SceneCell, Side, State, Studio, Track};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const VOICE_CHOICES: &[&str] = &["Ngọc Linh", "Trúc Ly", "Ngọc Huyền", "Demo Lecture", "Demo TikTok"];
const NARRATOR: &str = "Người dẫn chuyện";
const SAME_VOICE: &str = "Theo phim";

// ---------- Luồng vẽ ----------

enum Ask {
    Frame { film: Arc<Film>, scene: usize, t: f64, w: u32, h: u32, mouths: Arc<Mouths>, highlight: u32 },
    Thumb { key: u64, film: Arc<Film>, scene: usize },
    Icon { key: String, kind: Kind, id: String },
}

enum Drawn {
    Frame(slint::SharedPixelBuffer<slint::Rgba8Pixel>),
    Thumb(u64, slint::SharedPixelBuffer<slint::Rgba8Pixel>),
    Icon(String, slint::SharedPixelBuffer<slint::Rgba8Pixel>),
    Failed(String),
}

fn buffer(p: &resvg::tiny_skia::Pixmap) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
    slint::SharedPixelBuffer::clone_from_slice(p.data(), p.width(), p.height())
}

fn picture(b: slint::SharedPixelBuffer<slint::Rgba8Pixel>) -> slint::Image {
    // điểm ảnh của bộ vẽ đã nhân sẵn độ trong
    slint::Image::from_rgba8_premultiplied(b)
}

/// Vẽ ở luồng riêng để giao diện không khựng. Khung mới nhất được ưu tiên, ảnh nhỏ vẽ lúc rảnh.
fn painter(project: PathBuf) -> (Sender<Ask>, Receiver<Drawn>) {
    let (ask_tx, ask_rx) = channel::<Ask>();
    let (done_tx, done_rx) = channel();
    std::thread::spawn(move || {
        let mut renderer = match Renderer::new(project) {
            Ok(r) => r,
            Err(x) => {
                let _ = done_tx.send(Drawn::Failed(x));
                return;
            }
        };
        let (mut frame, mut later) = (None, VecDeque::new());
        loop {
            if frame.is_none() && later.is_empty() {
                match ask_rx.recv() {
                    Ok(a) => later.push_back(a),
                    Err(_) => return,
                }
            }
            later.extend(ask_rx.try_iter());
            // trong hàng đợi chỉ khung mới nhất còn đáng vẽ
            let mut rest = VecDeque::new();
            for a in later.drain(..) {
                if matches!(a, Ask::Frame { .. }) { frame = Some(a) } else { rest.push_back(a) }
            }
            later = rest;
            let sent = match frame.take().or_else(|| later.pop_front()) {
                Some(Ask::Frame { film, scene, t, w, h, mouths, highlight }) => {
                    let Some(mut out) = resvg::tiny_skia::Pixmap::new(w, h) else { continue };
                    renderer.draw(&film, scene, t, &mouths, &mut out);
                    if let Some(item) = film.scenes.get(scene).and_then(|s| s.items.iter().find(|i| i.id == highlight)) {
                        renderer.highlight(item, &mut out);
                    }
                    done_tx.send(Drawn::Frame(buffer(&out)))
                }
                Some(Ask::Thumb { key, film, scene }) => {
                    let (w, h) = if film.width > film.height { (192, 108) } else { (108, 192) };
                    let Some(mut out) = resvg::tiny_skia::Pixmap::new(w, h) else { continue };
                    let at = film.scenes.get(scene).map_or(0.0, |s| s.duration * 0.6);
                    renderer.draw(&film, scene, at, &Mouths::new(), &mut out);
                    done_tx.send(Drawn::Thumb(key, buffer(&out)))
                }
                Some(Ask::Icon { key, kind, id }) => match renderer.icon(kind, &id, 128) {
                    Some(out) => done_tx.send(Drawn::Icon(key, buffer(&out))),
                    None => continue,
                },
                None => continue,
            };
            if sent.is_err() {
                return;
            }
        }
    });
    (ask_tx, done_rx)
}

pub enum Done {
    Progress(u32),
    /// (tên phim, kết quả, xuất tiếp sau khi có tiếng?)
    Voices(String, Result<Voiced, String>, bool),
    Exported(Result<String, String>),
    Photo(PathBuf),
}

/// Đang kéo một thứ trên khung xem.
struct CanvasDrag {
    id: u32,
    grab: (f32, f32),
    before: Film,
}

pub struct StudioState {
    film: Film,
    /// tên file trong films/ (rỗng = phim chưa từng lưu)
    name: String,
    history: History,
    selected: u32,
    time: f64,
    playing: bool,
    speed: f64,
    loop_scene: bool,
    audio: Option<Engine>,
    clock: (Instant, f64),
    ask: Sender<Ask>,
    drawn: Receiver<Drawn>,
    drawing: bool,
    redraw: bool,
    dirty: Option<Instant>,
    /// nội dung đã ghi lần cuối, để nhận ra thay đổi từ bên ngoài (Claude)
    on_disk: String,
    checked_disk: Instant,
    mouths: Arc<Mouths>,
    thumbs: HashMap<u64, slint::Image>,
    asked_thumbs: std::collections::HashSet<u64>,
    /// dự án đang thu gọn trong danh sách phim
    collapsed: std::collections::HashSet<String>,
    icons: HashMap<String, slint::Image>,
    drag: Option<CanvasDrag>,
    /// phim Claude đang viết
    awaiting: Option<String>,
    /// đang chờ người dùng chọn hướng: (tên phim, ý tưởng gốc, khung dọc)
    outline: Option<(String, String, bool)>,
    outline_note: bool,
    cards: Rc<VecModel<LibCard>>,
    scene_cells: Rc<VecModel<SceneCell>>,
    /// giữ nguyên một model: dựng lại danh sách giữa lúc đang giữ chuột sẽ làm mất cú kéo
    blocks: Rc<VecModel<Block>>,
    props: Rc<VecModel<PropRow>>,
    loaded: bool,
}

impl StudioState {
    pub fn new(project: &Path) -> Self {
        let (ask, drawn) = painter(project.to_path_buf());
        StudioState { film: model::sample(), name: String::new(), history: History::default(), selected: 0, time: 0.0, playing: false, speed: 1.0, loop_scene: false, audio: None, clock: (Instant::now(), 0.0), ask, drawn, drawing: false, redraw: true, dirty: None, on_disk: String::new(), checked_disk: Instant::now(), mouths: Arc::default(), thumbs: HashMap::new(), asked_thumbs: Default::default(), collapsed: Default::default(), icons: HashMap::new(), drag: None, awaiting: None, outline: None, outline_note: false, cards: Rc::default(), scene_cells: Rc::default(), blocks: Rc::default(), props: Rc::default(), loaded: false }
    }
}

fn clock_text(t: f64) -> String {
    format!("{:02}:{:04.1}", (t / 60.0) as u64, t % 60.0)
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Actor => "Nhân vật",
        Kind::Text => "Chữ",
        Kind::Line => "Lời thoại",
        Kind::Action => "Động tác",
        Kind::Prop => "Đồ vật",
        Kind::Photo => "Ảnh thật",
    }
}

fn label_of(list: &[(&str, &str)], id: &str) -> String {
    list.iter().find(|x| x.0 == id).map_or(id.to_string(), |x| x.1.to_string())
}

fn item_label(film: &Film, scene: usize, i: &Item) -> String {
    let actor = |id: u32| film.scenes[scene].items.iter().find(|a| a.id == id).map(|a| a.name.clone()).unwrap_or_default();
    match i.kind {
        Kind::Text => i.text.clone(),
        Kind::Line => media::shown_text(&i.text),
        Kind::Action => format!("{}: {}", actor(i.actor), label_of(ACTIONS, &i.action)),
        Kind::Prop => studio_art::props().find(|p| p.0 == i.asset).map_or(i.asset.clone(), |p| p.1.to_string()),
        Kind::Photo => if i.text.is_empty() { "Ảnh".into() } else { i.text.clone() },
        Kind::Actor => i.name.clone(),
    }
}

/// Mã của một cảnh để biết khi nào phải vẽ lại ảnh nhỏ.
fn scene_key(film: &Film, scene: usize) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    (film.width, film.height, film.subtitles, serde_json::to_string(&film.scenes[scene]).unwrap_or_default()).hash(&mut h);
    h.finish()
}

/// Ngang / cao của một mục trên khung, ước lượng đủ để bấm chọn (không cần bộ vẽ).
fn aspect_of(item: &Item) -> f32 {
    match item.kind {
        Kind::Actor => studio_art::ACTOR_ASPECT,
        Kind::Photo => 500.0 / 470.0,
        Kind::Prop => studio_art::prop_aspect(&item.asset),
        _ => (item.text.chars().count() as f32 * 0.58 / 1.4).clamp(1.5, 16.0),
    }
}

/// Mục trên cùng nằm dưới điểm (fx, fy) tại giây `t` của cảnh.
fn hit(film: &Film, scene: usize, t: f64, fx: f32, fy: f32) -> Option<u32> {
    let (w, h) = (film.width as f32, film.height as f32);
    let order = |k: Kind| match k {
        Kind::Text => 2,
        Kind::Photo => 1,
        _ => 0,
    };
    let mut list: Vec<&Item> = film.scenes.get(scene)?.items.iter().filter(|i| matches!(i.kind, Kind::Actor | Kind::Prop | Kind::Photo | Kind::Text) && (i.kind == Kind::Actor || (t >= i.start && t <= i.start + i.dur))).collect();
    list.sort_by(|a, b| order(a.kind).cmp(&order(b.kind)).then(a.y.total_cmp(&b.y)));
    list.iter()
        .rev()
        .find(|i| {
            let (x0, y0, x1, y1) = model::bounds(i, aspect_of(i), w, h);
            (x0..=x1).contains(&(fx * w)) && (y0..=y1).contains(&(fy * h))
        })
        .map(|i| i.id)
}

impl State {
    pub fn init_studio(&mut self, app: &App) {
        let ui = app.global::<Studio>();
        ui.set_cards(ModelRc::from(self.studio.cards.clone()));
        ui.set_scenes(ModelRc::from(self.studio.scene_cells.clone()));
        ui.set_blocks(ModelRc::from(self.studio.blocks.clone()));
        ui.set_props(ModelRc::from(self.studio.props.clone()));
        let mut filters: Vec<slint::SharedString> = vec!["Tất cả nhóm".into()];
        filters.extend(media::lemo_cats().into_iter().skip(1).map(Into::into));
        ui.set_lemo_filters(ModelRc::new(VecModel::from(filters)));
    }

    /// Hiện phong cách Lemo đang chọn (tên + ảnh) ở tab Dự án; nhóm 0 = chưa chọn.
    fn lemo_show(&mut self, app: &App) {
        let ui = app.global::<Studio>();
        let (cat, pick) = (ui.get_lemo_cat().max(0) as usize, ui.get_lemo_pick().max(0) as usize);
        let chosen = media::lemo_cards(cat).into_iter().find(|c| c.0 == cat && c.1 == pick).filter(|_| cat > 0);
        ui.set_lemo_name(chosen.map_or("", |c| c.2).into());
        ui.set_lemo_thumb(chosen.map(|c| crate::lemo_thumbs::image(c.3)).unwrap_or_default());
    }

    /// Mở lưới ảnh phong cách (hoặc lọc lại theo nhóm đang chọn ở ô lọc).
    pub fn lemo_open(&mut self, app: &App) {
        let ui = app.global::<Studio>();
        let (cat, pick) = (ui.get_lemo_cat().max(0) as usize, ui.get_lemo_pick().max(0) as usize);
        let cards: Vec<LibCard> = media::lemo_cards(ui.get_lemo_filter().max(0) as usize)
            .into_iter()
            .map(|(c, p, name, slug)| LibCard { id: slug.into(), label: name.into(), thumb: crate::lemo_thumbs::image(slug), selected: c == cat && p == pick })
            .collect();
        ui.set_lemo_cards(ModelRc::new(VecModel::from(cards)));
        ui.set_lemo_gallery_open(true);
    }

    pub fn lemo_choose(&mut self, app: &App, slug: &str) {
        let ui = app.global::<Studio>();
        if let Some(c) = media::lemo_cards(0).into_iter().find(|c| c.3 == slug) {
            ui.set_lemo_cat(c.0 as i32);
            ui.set_lemo_pick(c.1 as i32);
        }
        self.lemo_show(app);
        ui.set_lemo_gallery_open(false);
    }

    pub fn lemo_clear(&mut self, app: &App) {
        app.global::<Studio>().set_lemo_cat(0);
        self.lemo_show(app);
    }

    /// Mở phim mới sửa gần nhất của dự án; chưa có thì hiện phim mẫu (chưa ghi file cho tới khi sửa).
    pub fn load_studio(&mut self, app: &App) {
        if self.studio.loaded {
            return;
        }
        self.studio.loaded = true;
        match media::list(&self.project).first() {
            Some(first) => {
                let name = first.name.clone();
                self.open_film(app, &name);
            }
            // chưa có phim thì mở phim trống (phim mẫu có nút "Phim mẫu"), kẻo xoá rồi nó hiện lại
            None => self.show_film(app, model::Film::default(), String::new()),
        }
        self.render_library(app);
        self.render_films(app);
    }

    fn show_film(&mut self, app: &App, film: Film, name: String) {
        self.studio_pause(app);
        let s = &mut self.studio;
        s.on_disk = if name.is_empty() { String::new() } else { film.to_json() };
        s.film = film;
        s.name = name;
        s.history = History::default();
        s.selected = 0;
        s.time = 0.0;
        s.dirty = None;
        self.film_changed(app);
        app.global::<Studio>().set_scroll(0.0);
    }

    pub fn studio_time(&self) -> f64 {
        self.studio.time
    }

    pub fn open_film(&mut self, app: &App, name: &str) {
        self.save_film_now(app);
        match media::load(&self.project, name) {
            Ok(film) => {
                self.show_film(app, film, name.to_string());
                self.render_films(app);
            }
            Err(x) => self.toast(app, x, true),
        }
    }

    /// Phim mới: lưu ngay để có tên trong danh sách.
    pub fn new_film(&mut self, app: &App, mut film: Film) {
        self.save_film_now(app);
        if film.project.is_empty() && film.title == Film::default().title {
            film.project = self.studio.film.project.clone(); // phim trống mới nằm cùng dự án với phim đang mở
        }
        let name = media::free_stem(&media::films_dir(&self.project), &media::slug(&film.title), "json");
        self.show_film(app, film, name);
        self.studio.on_disk.clear();
        self.studio.dirty = Some(Instant::now());
        self.save_film_now(app);
    }

    fn save_film_now(&mut self, app: &App) {
        if self.studio.dirty.take().is_none() {
            return;
        }
        if self.studio.name.is_empty() {
            self.studio.name = media::free_stem(&media::films_dir(&self.project), &media::slug(&self.studio.film.title), "json");
        }
        match media::save(&self.project, &self.studio.name, &self.studio.film) {
            Ok(()) => {
                self.studio.on_disk = self.studio.film.to_json();
                self.render_films(app);
            }
            Err(x) => self.toast(app, x, true),
        }
    }

    /// Mọi thay đổi trên phim đi qua đây: ghi lịch sử, đánh dấu cần lưu, vẽ lại.
    fn edit(&mut self, app: &App, change: impl FnOnce(&mut Film)) {
        let before = self.studio.film.clone();
        change(&mut self.studio.film);
        if self.studio.film != before {
            self.studio.history.push(before);
            self.studio.dirty = Some(Instant::now());
            self.film_changed(app);
        }
    }

    fn film_changed(&mut self, app: &App) {
        let s = &mut self.studio;
        s.audio = None; // tiếng trộn cũ không còn đúng
        s.time = s.time.clamp(0.0, s.film.total());
        if s.selected != 0 && s.film.find(s.selected).is_none() {
            s.selected = 0;
        }
        s.mouths = Arc::new(media::mouths(&self.project, &s.film));
        let ui = app.global::<Studio>();
        ui.set_title(format!("{} · {} cảnh · {}", s.film.title, s.film.scenes.len(), clock_text(s.film.total())).into());
        ui.set_total(s.film.total() as f32);
        ui.set_frame_aspect(s.film.width as f32 / s.film.height as f32);
        ui.set_subtitles(s.film.subtitles);
        ui.set_notes(s.film.notes.as_str().into());
        let (can_undo, can_redo) = s.history.can();
        ui.set_can_undo(can_undo);
        ui.set_can_redo(can_redo);
        self.render_timeline(app);
        self.render_props(app);
        self.update_time(app);
    }

    pub fn render_timeline(&mut self, app: &App) {
        let ui = app.global::<Studio>();
        let film = self.studio.film.clone();
        let shared = Arc::new(film.clone());
        let (current, _) = film.scene_at(self.studio.time);
        let cells: Vec<SceneCell> = (0..film.scenes.len())
            .map(|i| {
                let key = scene_key(&film, i);
                if !self.studio.thumbs.contains_key(&key) && self.studio.asked_thumbs.insert(key) {
                    let _ = self.studio.ask.send(Ask::Thumb { key, film: shared.clone(), scene: i });
                }
                let s = &film.scenes[i];
                SceneCell { from: film.scene_start(i) as f32, len: s.duration as f32, label: format!("{} · {}", i + 1, s.name).into(), sub: format!("{:.1}s", s.duration).into(), thumb: self.studio.thumbs.get(&key).cloned().unwrap_or_default(), selected: i == current }
            })
            .collect();
        crate::sync(&self.studio.scene_cells, cells);

        let layers = [(Kind::Text, "Chữ", 0), (Kind::Line, "Lời", 1), (Kind::Action, "Động tác", 2), (Kind::Prop, "Đồ vật", 3), (Kind::Photo, "Ảnh thật", 4)];
        let (mut tracks, mut blocks, mut top) = (Vec::new(), Vec::new(), 0.0f32);
        for (kind, label, color) in layers {
            let mine: Vec<(usize, &Item)> = film.scenes.iter().enumerate().flat_map(|(n, s)| s.items.iter().filter(move |i| i.kind == kind).map(move |i| (n, i))).collect();
            let spans: Vec<(f64, f64)> = mine.iter().map(|(n, i)| (film.scene_start(*n) + i.start, film.scene_start(*n) + i.start + i.dur)).collect();
            let lanes = model::lanes(&spans);
            let rows = lanes.iter().max().map_or(1, |m| m + 1);
            tracks.push(Track { label: label.into(), y: top, h: rows as f32 * 23.0 + 3.0 });
            for (((n, item), (from, to)), lane) in mine.iter().zip(&spans).zip(&lanes) {
                blocks.push(Block { id: item.id as i32, from: *from as f32, len: (to - from) as f32, y: top + 1.0 + *lane as f32 * 23.0, label: item_label(&film, *n, item).into(), color, selected: item.id == self.studio.selected });
            }
            top += rows as f32 * 23.0 + 3.0;
        }
        ui.set_tracks(ModelRc::new(VecModel::from(tracks)));
        ui.set_tracks_height(top);
        crate::sync(&self.studio.blocks, blocks);
        self.render_ruler(app);
    }

    pub fn render_ruler(&mut self, app: &App) {
        let ui = app.global::<Studio>();
        let zoom = ui.get_zoom().max(1.0) as f64;
        let step = [1.0, 2.0, 5.0, 10.0, 30.0, 60.0].into_iter().find(|s| s * zoom >= 48.0).unwrap_or(60.0);
        let count = ((self.studio.film.total() / step) as usize + 8).min(2000);
        let marks: Vec<Mark> = (0..count).map(|i| Mark { at: (i as f64 * step) as f32, label: format!("{}:{:02}", (i as f64 * step) as u64 / 60, (i as f64 * step) as u64 % 60).into() }).collect();
        ui.set_marks(ModelRc::new(VecModel::from(marks)));
    }

    fn render_films(&mut self, app: &App) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let films = media::list(&self.project);
        // nhóm theo dự án, nhóm có phim mới sửa nhất đứng trước (list đã xếp mới trước)
        let mut groups: Vec<(String, Vec<media::FilmInfo>)> = Vec::new();
        for f in films {
            match groups.iter_mut().find(|g| g.0 == f.project) {
                Some(g) => g.1.push(f),
                None => groups.push((f.project.clone(), vec![f])),
            }
        }
        let mut cards: Vec<FilmCard> = Vec::new();
        for (project, items) in groups {
            let open = !self.studio.collapsed.contains(&project);
            let label = if project.is_empty() { "Chưa phân dự án".to_string() } else { project.clone() };
            cards.push(FilmCard { header: true, open, current: false, title: format!("{label} ({})", items.len()).into(), sub: "".into(), name: project.into() });
            if open {
                for f in items {
                    cards.push(FilmCard { header: false, open: true, current: f.name == self.studio.name, sub: format!("{} cảnh · {} · {}", f.scenes, clock_text(f.seconds), crate::library::ago_text(now, f.modified)).into(), title: f.title.into(), name: f.name.into() });
                }
            }
        }
        app.global::<Studio>().set_films(ModelRc::new(VecModel::from(cards)));
    }

    /// Thu gọn / mở một dự án trong danh sách phim.
    pub fn toggle_project(&mut self, app: &App, project: &str) {
        if !self.studio.collapsed.remove(project) {
            self.studio.collapsed.insert(project.to_string());
        }
        self.render_films(app);
    }

    pub fn open_library(&mut self, app: &App, tab: &str) {
        app.global::<Studio>().set_lib_tab(tab.into());
        self.render_library(app);
    }

    fn render_library(&mut self, app: &App) {
        let tab = app.global::<Studio>().get_lib_tab().to_string();
        let (current, _) = self.studio.film.scene_at(self.studio.time);
        let background = self.studio.film.scenes[current].background.clone();
        let list: Vec<(Kind, String, String)> = match tab.as_str() {
            "nhan-vat" => studio_art::characters().map(|(id, name)| (Kind::Actor, id.to_string(), name.to_string())).collect(),
            "do-vat" => studio_art::props().map(|(id, name)| (Kind::Prop, id.to_string(), name.to_string())).collect(),
            "boi-canh" => BACKGROUNDS.iter().map(|(id, name)| (Kind::Photo, id.to_string(), name.to_string())).collect(),
            _ => Vec::new(),
        };
        let cards: Vec<LibCard> = list
            .into_iter()
            .map(|(kind, id, name)| {
                let key = format!("{tab}/{id}");
                if !self.studio.icons.contains_key(&key) {
                    if tab == "boi-canh" {
                        // ảnh nhỏ của bối cảnh = một cảnh trống
                        let mut only = Film { subtitles: false, ..Default::default() };
                        only.scenes[0].background = id.clone();
                        let thumb = scene_key(&only, 0);
                        if let Some(img) = self.studio.thumbs.get(&thumb) {
                            self.studio.icons.insert(key.clone(), img.clone());
                        } else if self.studio.asked_thumbs.insert(thumb) {
                            let _ = self.studio.ask.send(Ask::Thumb { key: thumb, film: Arc::new(only), scene: 0 });
                        }
                    } else {
                        let _ = self.studio.ask.send(Ask::Icon { key: key.clone(), kind, id: id.clone() });
                    }
                }
                LibCard { selected: tab == "boi-canh" && id == background, thumb: self.studio.icons.get(&key).cloned().unwrap_or_default(), label: name.into(), id: id.into() }
            })
            .collect();
        self.studio.cards.set_vec(cards);
    }

    // ---------- Thuộc tính ----------
    fn render_props(&mut self, app: &App) {
        let ui = app.global::<Studio>();
        let film = &self.studio.film;
        let (current, _) = film.scene_at(self.studio.time);
        let mut rows = Vec::new();
        let row = |key: &str, label: &str, kind: &str, value: String| PropRow { key: key.into(), label: label.into(), kind: kind.into(), value: value.into(), options: ModelRc::default(), current: 0 };
        let choice = |key: &str, label: &str, options: Vec<String>, chosen: &str| {
            let current = options.iter().position(|o| o == chosen).unwrap_or(0) as i32;
            let options: Vec<SharedString> = options.into_iter().map(Into::into).collect();
            PropRow { key: key.into(), label: label.into(), kind: "choice".into(), value: chosen.into(), options: ModelRc::new(VecModel::from(options)), current }
        };
        let names = |list: &[(&str, &str)]| list.iter().map(|x| x.1.to_string()).collect::<Vec<_>>();
        let mut icon = None;
        let selected = film.find(self.studio.selected);
        let title = match selected {
            None => {
                let s = &film.scenes[current];
                rows.push(row("canh.ten", "Tên cảnh", "field", s.name.clone()));
                rows.push(row("canh.dai", "Dài (giây) — Enter để áp dụng", "field", format!("{:.1}", s.duration)));
                rows.push(choice("canh.nen", "Bối cảnh", names(BACKGROUNDS), &label_of(BACKGROUNDS, &s.background)));
                rows.push(row("", "CẢ PHIM", "head", String::new()));
                rows.push(row("phim.ten", "Tên phim — Enter để áp dụng", "field", film.title.clone()));
                rows.push(row("phim.du-an", "Dự án (để gom phim) — Enter để áp dụng", "field", film.project.clone()));
                rows.push(choice("phim.khung", "Khung hình", vec!["Ngang 16:9".into(), "Dọc 9:16".into()], if film.width > film.height { "Ngang 16:9" } else { "Dọc 9:16" }));
                rows.push(choice("phim.giong", "Giọng đọc chung", VOICE_CHOICES.iter().map(|v| v.to_string()).collect(), &film.voice));
                format!("Cảnh {}/{}", current + 1, film.scenes.len())
            }
            Some((n, k)) => {
                let item = &film.scenes[n].items[k];
                let actors: Vec<(u32, String)> = film.scenes[n].items.iter().filter(|a| a.kind == Kind::Actor).map(|a| (a.id, a.name.clone())).collect();
                let speaker = |with_narrator: bool| {
                    let mut options: Vec<String> = if with_narrator { vec![NARRATOR.into()] } else { Vec::new() };
                    options.extend(actors.iter().map(|a| a.1.clone()));
                    let chosen = actors.iter().find(|a| a.0 == item.actor).map_or(NARRATOR.to_string(), |a| a.1.clone());
                    choice("actor", if with_narrator { "Người nói" } else { "Nhân vật" }, options, &chosen)
                };
                let voices = || std::iter::once(SAME_VOICE.to_string()).chain(VOICE_CHOICES.iter().map(|v| v.to_string())).collect::<Vec<_>>();
                let voice_now = if item.voice.is_empty() { SAME_VOICE } else { &item.voice };
                let number = |v: f32| format!("{v:.3}");
                match item.kind {
                    Kind::Actor => {
                        icon = Some(("nhan-vat", item.asset.clone()));
                        rows.push(row("name", "Tên", "field", item.name.clone()));
                        let list: Vec<(&str, &str)> = studio_art::characters().collect();
                        rows.push(choice("asset", "Hình nhân vật", names(&list), &label_of(&list, &item.asset)));
                        rows.push(choice("expression", "Nét mặt", names(EXPRESSIONS), &label_of(EXPRESSIONS, &item.expression)));
                        rows.push(choice("voice", "Giọng riêng", voices(), voice_now));
                        rows.push(row("flip", "Quay sang trái", "check", if item.flip { "1" } else { "0" }.into()));
                    }
                    Kind::Text => {
                        rows.push(row("text", "Chữ", "area", item.text.clone()));
                        rows.push(row("color", "Màu (#rrggbb) — Enter", "field", item.color.clone()));
                    }
                    Kind::Line => {
                        rows.push(row("text", "Lời đọc (bọc tiếng Anh trong <en>…</en>)", "area", item.text.clone()));
                        rows.push(speaker(true));
                        rows.push(choice("voice", "Giọng riêng", voices(), voice_now));
                        let has = if item.audio.is_empty() { "Chưa tạo giọng cho lời này." } else { "Đã có tiếng." };
                        rows.push(row("", has, "head", String::new()));
                    }
                    Kind::Action => {
                        rows.push(speaker(false));
                        rows.push(choice("action", "Động tác", names(ACTIONS), &label_of(ACTIONS, &item.action)));
                        if item.action == "walk" {
                            rows.push(row("to_x", "Đi tới vị trí ngang (0–1) — Enter", "field", number(item.to_x)));
                        }
                    }
                    Kind::Prop => {
                        icon = Some(("do-vat", item.asset.clone()));
                        let list: Vec<(&str, &str)> = studio_art::props().collect();
                        rows.push(choice("asset", "Hình", names(&list), &label_of(&list, &item.asset)));
                        rows.push(row("flip", "Lật ngang", "check", if item.flip { "1" } else { "0" }.into()));
                    }
                    Kind::Photo => {
                        rows.push(row("text", "Chú thích", "area", item.text.clone()));
                        rows.push(row("", &format!("Ảnh: {}", item.asset), "head", String::new()));
                    }
                }
                if matches!(item.kind, Kind::Actor | Kind::Text | Kind::Prop | Kind::Photo) {
                    rows.push(row("x", "Vị trí ngang (0–1) — Enter", "field", number(item.x)));
                    rows.push(row("y", "Vị trí dọc (0–1) — Enter", "field", number(item.y)));
                    rows.push(row("scale", if item.kind == Kind::Text { "Cỡ chữ — Enter" } else { "Cỡ — Enter" }, "field", number(item.scale)));
                }
                if item.kind != Kind::Actor {
                    rows.push(row("start", "Bắt đầu ở giây (trong cảnh) — Enter", "field", format!("{:.2}", item.start)));
                    rows.push(row("dur", "Dài (giây) — Enter", "field", format!("{:.2}", item.dur)));
                }
                if item.kind == Kind::Actor {
                    rows.push(row("them-dong-tac", "+ Động tác cho nhân vật này", "button", String::new()));
                    rows.push(row("them-loi", "+ Lời thoại của nhân vật này", "button", String::new()));
                }
                rows.push(row("xoa", "Xoá mục này", "button", String::new()));
                format!("{} · cảnh {}", kind_name(item.kind), n + 1)
            }
        };
        let label = match selected {
            Some((n, k)) => format!("Đang chọn: {} · {}", kind_name(film.scenes[n].items[k].kind), item_label(film, n, &film.scenes[n].items[k])),
            None => format!("Đang chọn: cảnh {} · {}", current + 1, film.scenes[current].name),
        };
        let image = icon.and_then(|(tab, id)| {
            let key = format!("{tab}/{id}");
            let found = self.studio.icons.get(&key).cloned();
            if found.is_none() {
                let _ = self.studio.ask.send(Ask::Icon { key, kind: if tab == "nhan-vat" { Kind::Actor } else { Kind::Prop }, id });
            }
            found
        });
        ui.set_props_title(title.into());
        ui.set_selected_label(label.into());
        ui.set_has_selection(self.studio.selected != 0);
        ui.set_has_icon(image.is_some());
        ui.set_props_icon(image.unwrap_or_default());
        // đang gõ trong ô nhiều dòng thì không dựng lại danh sách, kẻo mất con trỏ
        let same_shape = self.studio.props.row_count() == rows.len() && rows.iter().enumerate().all(|(i, r)| self.studio.props.row_data(i).is_some_and(|o| o.key == r.key && o.kind == r.kind && o.label == r.label));
        let unchanged = same_shape && rows.iter().enumerate().all(|(i, r)| self.studio.props.row_data(i).is_some_and(|o| o.value == r.value));
        if !unchanged {
            self.studio.props.set_vec(rows);
        }
    }

    pub fn prop_set(&mut self, app: &App, key: &str, value: &str) {
        let selected = self.studio.selected;
        let (current, _) = self.studio.film.scene_at(self.studio.time);
        let id_of = |list: &[(&str, &str)]| list.iter().find(|x| x.1 == value).map(|x| x.0.to_string());
        let number = value.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite());
        let area = self.studio.film.item(selected).is_some() && key == "text";
        if matches!(key, "canh.dai" | "x" | "y" | "scale" | "to_x" | "start" | "dur") && number.is_none() {
            return self.toast(app, "Nhập một con số.", true);
        }
        let apply = |film: &mut Film| {
            match key {
                "canh.ten" => film.scenes[current].name = value.to_string(),
                "canh.dai" => film.set_scene_duration(current, number.unwrap_or(5.0)),
                "canh.nen" => {
                    if let Some(id) = id_of(BACKGROUNDS) {
                        film.scenes[current].background = id;
                    }
                }
                "phim.ten" => {
                    if !value.trim().is_empty() {
                        film.title = value.trim().to_string();
                    }
                }
                "phim.du-an" => film.project = value.trim().to_string(),
                "phim.khung" => (film.width, film.height) = if value.starts_with("Dọc") { (1080, 1920) } else { (1920, 1080) },
                "phim.giong" => film.voice = value.to_string(),
                _ => {
                    let Some((s, _)) = film.find(selected) else { return };
                    let actor = film.scenes[s].items.iter().find(|a| a.kind == Kind::Actor && a.name == value).map_or(0, |a| a.id);
                    let list: Vec<(&str, &str)> = studio_art::characters().chain(studio_art::props()).collect();
                    let length = film.scenes[s].duration;
                    let Some(item) = film.item_mut(selected) else { return };
                    match key {
                        "name" => item.name = value.to_string(),
                        "text" => item.text = value.to_string(),
                        "color" => item.color = value.trim().to_string(),
                        "asset" => {
                            if let Some(id) = id_of(&list) {
                                item.asset = id;
                            }
                        }
                        "expression" => item.expression = id_of(EXPRESSIONS).unwrap_or_else(|| item.expression.clone()),
                        "action" => item.action = id_of(ACTIONS).unwrap_or_else(|| item.action.clone()),
                        "voice" => item.voice = if value == SAME_VOICE { String::new() } else { value.to_string() },
                        "flip" => item.flip = value == "1",
                        "actor" => item.actor = actor,
                        "x" => item.x = number.unwrap_or(0.5).clamp(-0.5, 1.5) as f32,
                        "y" => item.y = number.unwrap_or(0.5).clamp(-0.5, 1.5) as f32,
                        "to_x" => item.to_x = number.unwrap_or(0.5).clamp(-0.5, 1.5) as f32,
                        "scale" => item.scale = number.unwrap_or(0.2).clamp(0.02, 2.0) as f32,
                        "start" => item.start = number.unwrap_or(0.0).clamp(0.0, length - model::MIN_ITEM),
                        "dur" => item.dur = number.unwrap_or(1.0).clamp(model::MIN_ITEM, length - item.start),
                        _ => {}
                    }
                    item.dur = item.dur.min(length - item.start);
                }
            }
        };
        if area {
            // đang gõ: cập nhật hình và timeline nhưng giữ nguyên ô nhập; một lượt gõ là một bước hoàn tác
            let before = self.studio.film.clone();
            apply(&mut self.studio.film);
            if self.studio.film != before {
                if self.studio.dirty.is_none_or(|t| t.elapsed() > Duration::from_millis(600)) {
                    self.studio.history.push(before);
                }
                self.studio.dirty = Some(Instant::now());
                self.studio.audio = None;
                if let (Some(i), Some(item)) = ((0..self.studio.props.row_count()).find(|i| self.studio.props.row_data(*i).is_some_and(|r| r.key == "text")), self.studio.film.item(selected)) {
                    if let Some(mut row) = self.studio.props.row_data(i) {
                        row.value = item.text.as_str().into();
                        self.studio.props.set_row_data(i, row);
                    }
                }
                self.render_timeline(app);
                self.studio.redraw = true;
                app.global::<Studio>().set_can_undo(true);
            }
        } else {
            self.edit(app, apply);
            self.render_library(app);
        }
    }

    pub fn prop_button(&mut self, app: &App, key: &str) {
        match key {
            "them-dong-tac" => self.add_for_actor(app, Kind::Action),
            "them-loi" => self.add_for_actor(app, Kind::Line),
            "xoa" => self.studio_delete(app),
            _ => {}
        }
    }

    fn add_for_actor(&mut self, app: &App, kind: Kind) {
        let actor = self.studio.selected;
        let Some((scene, _)) = self.studio.film.find(actor) else { return };
        let (at_scene, local) = self.studio.film.scene_at(self.studio.time);
        let start = if at_scene == scene { local } else { 0.0 };
        let mut made = 0;
        self.edit(app, |f| made = f.add(scene, Item { actor, start, ..Item::new(kind) }));
        self.select_item(app, made);
    }

    pub fn select_item(&mut self, app: &App, id: u32) {
        self.studio.selected = id;
        if let Some((n, k)) = self.studio.film.find(id) {
            let item = &self.studio.film.scenes[n].items[k];
            let (from, to) = (self.studio.film.scene_start(n) + item.start, self.studio.film.scene_start(n) + item.start + item.dur);
            // chọn trên timeline mà vạch phát đang ở chỗ khác thì đưa vạch tới để nhìn thấy mục đó
            if !(from..to).contains(&self.studio.time) {
                self.studio.time = (from + (to - from).min(0.6)).min(self.studio.film.total());
                self.studio.audio = None;
            }
        }
        self.render_timeline(app);
        self.render_props(app);
        self.update_time(app);
    }

    pub fn lib_pick(&mut self, app: &App, id: &str) {
        self.studio_pause(app);
        let (scene, local) = self.studio.film.scene_at(self.studio.time);
        let tab = app.global::<Studio>().get_lib_tab().to_string();
        let mut made = 0;
        match (tab.as_str(), id) {
            ("boi-canh", _) => self.edit(app, |f| f.scenes[scene].background = id.to_string()),
            ("nhan-vat", _) => {
                let name = studio_art::characters().find(|c| c.0 == id).map_or("Nhân vật", |c| c.1).to_string();
                let count = self.studio.film.scenes[scene].items.iter().filter(|i| i.kind == Kind::Actor).count();
                let x = [0.3, 0.68, 0.5, 0.15, 0.85][count % 5];
                self.edit(app, |f| made = f.add(scene, Item { asset: id.to_string(), name: if count > 0 && f.scenes[scene].items.iter().any(|i| i.name == name) { format!("{name} {}", count + 1) } else { name }, x, ..Item::new(Kind::Actor) }));
            }
            ("do-vat", _) => self.edit(app, |f| made = f.add(scene, Item { asset: id.to_string(), start: local, dur: f.scenes[scene].duration - local, ..Item::new(Kind::Prop) })),
            (_, "chu") => self.edit(app, |f| made = f.add(scene, Item { start: local, ..Item::new(Kind::Text) })),
            (_, "loi") => self.edit(app, |f| made = f.add(scene, Item { start: local, ..Item::new(Kind::Line) })),
            (_, "anh") => {
                let tx = self.background.0.clone();
                std::thread::spawn(move || {
                    if let Some(file) = rfd::FileDialog::new().set_title("Chọn ảnh thật").add_filter("Ảnh", &["png", "jpg", "jpeg", "webp"]).pick_file() {
                        let _ = tx.send(Background::Studio(Done::Photo(file)));
                    }
                });
                return;
            }
            _ => return,
        }
        if made != 0 {
            self.select_item(app, made);
        }
        self.render_library(app);
    }

    /// Chép ảnh vào thư viện của dự án rồi chèn vào cảnh đang xem.
    pub fn add_photo(&mut self, app: &App, file: &Path) {
        let library = self.root("library");
        let extension = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp") {
            return self.toast(app, "Chỉ nhận ảnh png, jpg, webp.", true);
        }
        let stem = media::slug(&file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
        let target = format!("{}.{extension}", media::free_stem(&library, &stem, &extension));
        let copied = std::fs::create_dir_all(&library).and_then(|()| std::fs::copy(file, library.join(&target)).map(|_| ())).map_err(|x| format!("Không chép được ảnh: {x}"));
        if !self.report(app, copied) {
            return;
        }
        let (scene, local) = self.studio.film.scene_at(self.studio.time);
        let mut made = 0;
        self.edit(app, |f| made = f.add(scene, Item { asset: format!("library/{target}"), text: "Chú thích ảnh".into(), start: local, ..Item::new(Kind::Photo) }));
        self.select_item(app, made);
        self.load(app);
    }

    // ---------- Kéo trên khung xem ----------
    pub fn canvas_down(&mut self, app: &App, fx: f32, fy: f32) {
        self.studio_pause(app);
        let (scene, local) = self.studio.film.scene_at(self.studio.time);
        let found = hit(&self.studio.film, scene, local, fx, fy);
        self.studio.selected = found.unwrap_or(0);
        self.studio.drag = found.and_then(|id| self.studio.film.item(id).map(|i| CanvasDrag { id, grab: (fx - i.x, fy - i.y), before: self.studio.film.clone() }));
        self.render_timeline(app);
        self.render_props(app);
        self.studio.redraw = true;
    }

    pub fn canvas_move(&mut self, fx: f32, fy: f32) {
        let Some(drag) = &self.studio.drag else { return };
        let (id, grab) = (drag.id, drag.grab);
        if let Some(item) = self.studio.film.item_mut(id) {
            item.x = (fx - grab.0).clamp(-0.2, 1.2);
            item.y = (fy - grab.1).clamp(-0.2, 1.3);
            self.studio.redraw = true;
        }
    }

    /// Thả chuột: cả lượt kéo là một bước hoàn tác.
    pub fn canvas_up(&mut self, app: &App) {
        let Some(drag) = self.studio.drag.take() else { return };
        if drag.before != self.studio.film {
            self.studio.history.push(drag.before);
            self.studio.dirty = Some(Instant::now());
            self.film_changed(app);
        }
    }

    // ---------- Timeline ----------
    pub fn block_drag(&mut self, app: &App, id: u32, resize: bool, seconds: f64) {
        self.edit(app, |f| if resize { f.stretch(id, seconds) } else { f.shift(id, seconds) });
    }

    pub fn scene_down(&mut self, app: &App, index: usize) {
        self.studio_pause(app);
        self.studio.selected = 0;
        let (current, _) = self.studio.film.scene_at(self.studio.time);
        if current != index {
            self.studio.time = self.studio.film.scene_start(index);
        }
        self.render_timeline(app);
        self.render_props(app);
        self.render_library(app);
        self.update_time(app);
    }

    pub fn scene_drag(&mut self, app: &App, index: usize, seconds: f64) {
        self.edit(app, |f| {
            if let Some(d) = f.scenes.get(index).map(|s| s.duration) {
                f.set_scene_duration(index, ((d + seconds) * 10.0).round() / 10.0);
            }
        });
    }

    pub fn studio_undo(&mut self, app: &App, redo: bool) {
        self.studio_pause(app);
        let s = &mut self.studio;
        let moved = if redo { s.history.redo(&mut s.film) } else { s.history.undo(&mut s.film) };
        if moved {
            s.dirty = Some(Instant::now());
            self.film_changed(app);
            self.render_library(app);
        }
    }

    pub fn studio_split(&mut self, app: &App) {
        self.studio_pause(app);
        let t = self.studio.time;
        let before = self.studio.film.scenes.len();
        self.edit(app, |f| {
            f.split(t);
        });
        if self.studio.film.scenes.len() == before {
            self.toast(app, "Đưa vạch phát vào giữa cảnh (cách mép ít nhất 0,5 giây) rồi mới tách được.", true);
        }
    }

    pub fn studio_duplicate(&mut self, app: &App) {
        self.studio_pause(app);
        let selected = self.studio.selected;
        if selected != 0 {
            let mut made = None;
            self.edit(app, |f| made = f.duplicate_item(selected));
            if let Some(id) = made {
                self.select_item(app, id);
            }
        } else {
            let (current, _) = self.studio.film.scene_at(self.studio.time);
            self.edit(app, |f| {
                f.duplicate_scene(current);
            });
            self.go_to_scene(app, current + 1);
        }
    }

    pub fn studio_delete(&mut self, app: &App) {
        self.studio_pause(app);
        let selected = self.studio.selected;
        if selected != 0 {
            self.studio.selected = 0;
            self.edit(app, |f| f.remove(selected));
        } else {
            let (current, _) = self.studio.film.scene_at(self.studio.time);
            if self.studio.film.scenes.len() <= 1 {
                return self.toast(app, "Phim phải còn ít nhất một cảnh.", true);
            }
            self.edit(app, |f| {
                f.delete_scene(current);
            });
        }
        self.render_props(app);
    }

    pub fn studio_add_scene(&mut self, app: &App) {
        self.studio_pause(app);
        let (current, _) = self.studio.film.scene_at(self.studio.time);
        self.edit(app, |f| {
            f.add_scene(current);
        });
        self.go_to_scene(app, current + 1);
    }

    pub fn studio_move_scene(&mut self, app: &App, dir: i32) {
        self.studio_pause(app);
        let (current, local) = self.studio.film.scene_at(self.studio.time);
        let mut moved = None;
        self.edit(app, |f| moved = f.move_scene(current, dir));
        if let Some(to) = moved {
            self.studio.time = self.studio.film.scene_start(to) + local;
            self.film_changed(app);
        }
    }

    fn go_to_scene(&mut self, app: &App, index: usize) {
        let index = index.min(self.studio.film.scenes.len() - 1);
        self.studio.selected = 0;
        self.studio.time = self.studio.film.scene_start(index);
        self.studio.audio = None;
        self.render_timeline(app);
        self.render_props(app);
        self.render_library(app);
        self.update_time(app);
    }

    pub fn jump_scene(&mut self, app: &App, dir: i32) {
        self.studio_pause(app);
        let (current, _) = self.studio.film.scene_at(self.studio.time);
        self.go_to_scene(app, current.saturating_add_signed(dir as isize));
    }

    pub fn studio_seek(&mut self, app: &App, t: f64) {
        self.studio_pause(app);
        let (before, _) = self.studio.film.scene_at(self.studio.time);
        self.studio.time = t.clamp(0.0, self.studio.film.total());
        self.studio.audio = None;
        if self.studio.film.scene_at(self.studio.time).0 != before {
            self.studio.selected = 0;
            self.render_timeline(app);
            self.render_props(app);
            self.render_library(app);
        }
        self.update_time(app);
    }

    fn update_time(&mut self, app: &App) {
        let s = &mut self.studio;
        let (n, local) = s.film.scene_at(s.time);
        let ui = app.global::<Studio>();
        ui.set_time(s.time as f32);
        ui.set_time_text(format!("{} / {}", clock_text(s.time), clock_text(s.film.total())).into());
        ui.set_scene_text(format!("Cảnh {} · {} · {local:.1}s", n + 1, s.film.scenes[n].name).into());
        s.redraw = true;
    }

    // ---------- Phát thử ----------
    pub fn studio_pause(&mut self, app: &App) {
        self.studio.playing = false;
        if let Some(a) = self.studio.audio.as_mut() {
            let _ = a.set_playing(false);
        }
        app.global::<Studio>().set_playing(false);
        self.studio.redraw = true;
    }

    /// Trộn tiếng của phim thành một file tạm rồi mở nó làm đồng hồ chuẩn. Phim chưa có tiếng thì None.
    fn open_sound(&mut self) -> Result<Option<Engine>, String> {
        let plan = media::audio_plan(&self.project, &self.studio.film);
        if plan.is_empty() || self.device.is_none() {
            return Ok(None);
        }
        let total = self.studio.film.total();
        let mixed = std::env::temp_dir().join(format!("vs-phim-nghe-{:016x}.wav", media::mix_key(&plan, total)));
        if !mixed.is_file() {
            // shortcut: trộn ngay trên luồng giao diện (vài chục lời mất dưới một giây); phim rất dài thì chuyển sang luồng nền
            media::mix(&plan, total, &mixed)?;
        }
        Engine::open(&mixed, self.device.clone()).map(Some)
    }

    pub fn studio_toggle(&mut self, app: &App) {
        if self.studio.playing {
            return self.studio_pause(app);
        }
        if self.studio.time >= self.studio.film.total() - 0.05 {
            self.studio.time = 0.0;
        }
        match self.open_sound() {
            Ok(sound) => {
                self.studio.audio = sound;
                let mut failed = None;
                if let Some(a) = self.studio.audio.as_mut() {
                    let (speed, at) = (self.studio.speed, self.studio.time);
                    failed = a.set_speed(speed).and_then(|()| a.seek(at)).and_then(|()| a.set_playing(true)).err();
                }
                if let Some(x) = failed {
                    self.studio.audio = None;
                    self.toast(app, format!("Không phát được tiếng: {x}"), true);
                } else {
                    let voiced = media::audio_plan(&self.project, &self.studio.film).len();
                    let stale = media::stale_lines(&self.project, &self.studio.film).len();
                    if let Some(note) = media::sound_note(self.device.is_some(), voiced, stale) {
                        self.toast(app, note, false);
                    }
                }
            }
            Err(x) => self.toast(app, x, true),
        }
        self.studio.clock = (Instant::now(), self.studio.time);
        self.studio.playing = true;
        app.global::<Studio>().set_playing(true);
    }

    pub fn studio_speed(&mut self, app: &App, label: &str) {
        let playing = self.studio.playing;
        self.studio_pause(app);
        self.studio.speed = label.trim_end_matches('×').parse().unwrap_or(1.0);
        if playing {
            self.studio_toggle(app);
        }
    }

    pub fn studio_loop(&mut self, app: &App, on: bool) {
        self.studio.loop_scene = on;
        app.global::<Studio>().set_loop_scene(on);
    }

    pub fn studio_subtitles(&mut self, app: &App, on: bool) {
        self.edit(app, |f| f.subtitles = on);
    }

    pub fn studio_notes(&mut self, text: &str) {
        self.studio.film.notes = text.to_string();
        self.studio.dirty = Some(Instant::now());
    }

    fn advance(&mut self, app: &App) {
        if !self.studio.playing {
            return;
        }
        let (scene, _) = self.studio.film.scene_at(self.studio.time);
        let now = match self.studio.audio.as_mut() {
            Some(a) => {
                let _ = a.tick();
                if !a.playing && !a.waiting() { self.studio.film.total() } else { a.shown }
            }
            None => self.studio.clock.1 + self.studio.clock.0.elapsed().as_secs_f64() * self.studio.speed,
        };
        let total = self.studio.film.total();
        let end_of_scene = self.studio.film.scene_start(scene) + self.studio.film.scenes[scene].duration;
        if self.studio.loop_scene && now >= end_of_scene - 0.02 {
            self.studio.time = self.studio.film.scene_start(scene);
            self.studio.playing = false;
            return self.studio_toggle(app);
        }
        self.studio.time = now.min(total);
        if now >= total - 0.02 {
            self.studio_pause(app);
        }
        let changed = self.studio.film.scene_at(self.studio.time).0 != scene;
        if changed {
            self.render_timeline(app);
            self.render_props(app);
        }
        self.update_time(app);
        // giữ vạch phát trong tầm nhìn
        let ui = app.global::<Studio>();
        let visible = 700.0 / ui.get_zoom().max(1.0);
        if self.studio.time as f32 > ui.get_scroll() + visible || (self.studio.time as f32) < ui.get_scroll() {
            ui.set_scroll((self.studio.time as f32 - 1.0).max(0.0));
        }
    }

    // ---------- Giọng đọc và xuất ----------
    fn spawn_voices(&mut self, app: &App, jobs: Vec<media::VoiceJob>, allow_install: bool, then_export: bool) {
        let label = if allow_install { "Đang cài giọng đọc và tạo tiếng, lần đầu có thể lâu.".to_string() } else { format!("Đang tạo giọng cho {} lời thoại…", jobs.len()) };
        if self.start_job(app, &label, false) {
            let (project, name, tx) = (self.project.clone(), self.studio.name.clone(), self.background.0.clone());
            std::thread::spawn(move || {
                let result = media::make_voices(&project, &jobs, allow_install);
                let _ = tx.send(Background::Studio(Done::Voices(name, result, then_export)));
            });
        }
    }

    pub fn studio_voices(&mut self, app: &App) {
        let jobs = media::stale_lines(&self.project, &self.studio.film);
        if jobs.is_empty() {
            // tiếng đã đủ: chỉ còn việc chỉnh cảnh cho vừa khít với tiếng (phim gắn tiếng từ trước)
            let mut probe = self.studio.film.clone();
            if !media::fit_to_voices(&mut probe) {
                return self.toast(app, "Mọi lời thoại đã có tiếng và các cảnh đã vừa khít.", false);
            }
            self.edit(app, |f| {
                media::fit_to_voices(f);
            });
            self.studio.dirty.get_or_insert_with(Instant::now);
            self.save_film_now(app);
            return self.toast(app, "Đã chỉnh các cảnh cho vừa khít với giọng đọc (Hoàn tác được).", false);
        }
        self.studio.dirty.get_or_insert_with(Instant::now);
        self.save_film_now(app);
        self.spawn_voices(app, jobs, false, false);
    }

    pub fn install_voice(&mut self, app: &App, then_export: bool) {
        let jobs = media::stale_lines(&self.project, &self.studio.film);
        self.spawn_voices(app, jobs, true, then_export);
    }

    pub fn studio_export(&mut self, app: &App) {
        self.studio_pause(app);
        self.studio.dirty.get_or_insert_with(Instant::now);
        self.save_film_now(app);
        // lời chưa có tiếng thì tạo trước rồi mới xuất
        let jobs = media::stale_lines(&self.project, &self.studio.film);
        if !jobs.is_empty() {
            return self.spawn_voices(app, jobs, false, true);
        }
        if self.start_job(app, "Đang xuất video… 0%", false) {
            let (project, film, tx) = (self.project.clone(), self.studio.film.clone(), self.background.0.clone());
            std::thread::spawn(move || {
                let progress = tx.clone();
                let mut last = 0;
                let result = media::export(&project, &film, move |p| {
                    if p >= last + 4 || p == 100 {
                        last = p;
                        let _ = progress.send(Background::Studio(Done::Progress(p)));
                    }
                });
                let _ = tx.send(Background::Studio(Done::Exported(result)));
            });
        }
    }

    pub fn studio_save_frame(&mut self, app: &App) {
        let (scene, local) = self.studio.film.scene_at(self.studio.time);
        let result = Renderer::new(self.project.clone()).and_then(|mut r| {
            let mut frame = resvg::tiny_skia::Pixmap::new(self.studio.film.width, self.studio.film.height).ok_or("Cỡ khung lỗi")?;
            r.draw(&self.studio.film, scene, local, &self.studio.mouths, &mut frame);
            let folder = self.root("library");
            std::fs::create_dir_all(&folder).map_err(|x| x.to_string())?;
            let stem = format!("{}-khung-{}", media::slug(&self.studio.film.title), (self.studio.time * FPS) as u64);
            let name = format!("{}.png", media::free_stem(&folder, &stem, "png"));
            media::save_png(&frame, &folder.join(&name)).map(|()| name)
        });
        match result {
            Ok(name) => {
                self.toast(app, format!("Đã lưu ảnh vào Thư viện: {name}"), false);
                self.load(app);
            }
            Err(x) => self.toast(app, x, true),
        }
    }

    pub fn studio_done(&mut self, app: &App, done: Done) {
        match done {
            Done::Progress(p) => {
                if self.tools.job.is_some() {
                    self.set_job_text(app, format!("Đang xuất video… {p}%"));
                }
            }
            Done::Voices(name, Err(x), then_export) if x == media::VOICE_NOT_INSTALLED => {
                self.end_job(app);
                if name == self.studio.name && app.get_dialog().is_empty() {
                    self.ask(app, Pending::InstallVoice(then_export), "confirm", "Cài giọng đọc?".into(), "Máy này chưa có giọng đọc. Lần đầu cần tải thư viện VieNeu-TTS và mô hình (vài trăm MB đến hơn 1 GB, từ PyPI và Hugging Face). Tải xong thì đọc ngay trên máy.", "", "Tải và cài");
                }
            }
            Done::Voices(_, Err(x), _) => {
                self.end_job(app);
                self.toast(app, x, true);
            }
            Done::Voices(name, Ok(voiced), then_export) => {
                self.end_job(app);
                if name != self.studio.name {
                    return self.toast(app, "Đã tạo tiếng xong. Mở lại phim đó rồi bấm \"Tạo giọng đọc\" để gắn.", false);
                }
                let count = voiced.len();
                self.edit(app, |f| media::apply_voices(f, &voiced));
                self.studio.dirty.get_or_insert_with(Instant::now);
                self.save_film_now(app);
                if then_export {
                    self.studio_export(app);
                } else {
                    self.toast(app, format!("Đã gắn tiếng cho {count} lời thoại."), false);
                }
            }
            Done::Exported(result) => {
                self.end_job(app);
                match result {
                    Ok(name) => {
                        self.load(app);
                        self.toast(app, format!("Đã xuất {name}. Xem ở tab Video, mục Bản đã dựng."), false);
                    }
                    Err(x) => self.toast(app, x, true),
                }
            }
            Done::Photo(file) => self.add_photo(app, &file),
        }
    }

    // ---------- Phim đã lưu, Claude ----------
    pub fn ask_delete_film(&mut self, app: &App, name: String) {
        self.ask(app, Pending::DeleteFilm(name.clone()), "confirm", format!("Xoá phim \"{name}\"?"), "File phim được chuyển vào Thùng rác của Windows.", "", "Xoá");
    }

    pub fn delete_film(&mut self, app: &App, name: &str) {
        let removed = media::film_path(&self.project, name).and_then(|p| trash::delete(p).map_err(|x| x.to_string()));
        if !self.report(app, removed) {
            return;
        }
        if self.studio.name == name {
            self.studio.dirty = None;
            self.studio.name.clear();
            self.studio.loaded = false;
            self.load_studio(app);
        }
        self.render_films(app);
    }

    /// Nút "Claude viết": viết thẳng, hoặc (khi bật "chọn hướng trước") đề xuất hướng rồi chờ người dùng gõ lựa chọn vào cùng ô này.
    pub fn claude_write_film(&mut self, app: &App) {
        let ui = app.global::<Studio>();
        let typed = ui.get_idea().trim().to_string();
        if typed.is_empty() {
            let note = if self.studio.outline.is_some() { "Gõ hướng bạn chọn vào ô trước nhé." } else { "Nhập ý tưởng cho phim trước nhé." };
            return self.toast(app, note, true);
        }
        // Chọn phong cách Lemo: phim dựng bằng mã, không qua xưởng Studio; Claude làm trong work/<tên>/.
        if self.studio.outline.is_none() {
            if let Some(prompt) = media::lemo_prompt(&typed, ui.get_lemo_cat().max(0) as usize, ui.get_lemo_pick().max(0) as usize) {
                let shown = format!("Phim phong cách Lemo: {typed}");
                if self.ask_claude(app, prompt, shown) {
                    ui.set_idea("".into());
                    self.toast(app, "Claude đang làm phim Lemo ngoài xưởng Studio. Theo dõi ở khung Claude; xong sẽ có file trong work/.", false);
                }
                return;
            }
        }
        self.save_film_now(app);
        let (name, idea, portrait, choice) = match self.studio.outline.clone() {
            Some((name, idea, portrait)) => (name, idea, portrait, Some(typed.clone())),
            None => {
                let short: String = typed.split_whitespace().take(6).collect::<Vec<_>>().join(" ");
                let _ = std::fs::create_dir_all(media::films_dir(&self.project));
                let name = media::free_stem(&media::films_dir(&self.project), &media::slug(&short), "json");
                (name, typed.clone(), ui.get_idea_portrait(), None)
            }
        };
        let propose = choice.is_none() && ui.get_idea_choose();
        let (brief, shown) = match (&choice, propose) {
            (Some(c), _) => (media::Brief::Choice(c), format!("Chọn hướng: {typed}")),
            (None, true) => (media::Brief::Outline, format!("Đề xuất hướng cho phim: {idea}")),
            (None, false) => (media::Brief::Direct, format!("Viết phim cho Studio: {idea}")),
        };
        let prompt = media::write_prompt(&idea, &name, portrait, brief);
        if self.ask_claude(app, prompt, shown) {
            ui.set_idea("".into());
            if propose {
                self.studio.outline = Some((name, idea, portrait));
                self.studio.outline_note = true;
            } else {
                self.studio.outline = None;
                self.studio.awaiting = Some(name);
            }
        }
    }

    pub fn outline_cancel(&mut self, app: &App) {
        self.studio.outline = None;
        self.studio.outline_note = false;
        self.toast(app, "Đã bỏ phần chờ chọn hướng. Gõ ý tưởng mới nếu muốn.", false);
    }

    /// Gọi liên tục từ vòng lặp giao diện.
    pub fn tick_studio(&mut self, app: &App) {
        let ui = app.global::<Studio>();
        let mut library_changed = false;
        let mut thumbs_changed = false;
        while let Ok(done) = self.studio.drawn.try_recv() {
            match done {
                Drawn::Frame(b) => {
                    self.studio.drawing = false;
                    ui.set_frame(picture(b));
                }
                Drawn::Thumb(key, b) => {
                    self.studio.thumbs.insert(key, picture(b));
                    thumbs_changed = true;
                    library_changed |= ui.get_lib_tab() == "boi-canh";
                }
                Drawn::Icon(key, b) => {
                    self.studio.icons.insert(key, picture(b));
                    library_changed = true;
                }
                Drawn::Failed(x) => self.toast(app, x, true),
            }
        }
        if thumbs_changed {
            self.render_timeline(app);
        }
        if library_changed {
            self.render_library(app);
            if self.studio.film.item(self.studio.selected).is_some_and(|i| matches!(i.kind, Kind::Actor | Kind::Prop)) && !ui.get_has_icon() {
                self.render_props(app);
            }
        }

        let busy = app.global::<Side>().get_busy();
        if self.studio.outline_note && !busy {
            self.studio.outline_note = false;
            self.toast(app, "Claude đã đề xuất vài hướng ngay trong khung Claude viết phim. Gõ hướng bạn chọn rồi bấm \"Gửi lựa chọn\".", false);
        }
        ui.set_outline_waiting(self.studio.outline.is_some());
        if self.studio.outline.is_some() && !busy {
            let rows: Vec<(String, String)> = app.global::<Side>().get_chat().iter().map(|m| (m.kind.to_string(), m.text.to_string())).collect();
            let answer = media::last_answer(&rows);
            if ui.get_outline_text() != answer.as_str() {
                ui.set_outline_text(answer.into());
            }
        } else if self.studio.outline.is_none() && !ui.get_outline_text().is_empty() {
            ui.set_outline_text("".into());
        }
        if ui.get_claude_busy() != busy {
            ui.set_claude_busy(busy);
        }
        if busy {
            let chat = app.global::<Side>().get_chat();
            let last = chat.row_count().checked_sub(1).and_then(|i| chat.row_data(i)).map(|m| m.text.to_string()).unwrap_or_default();
            ui.set_claude_status(last.replace('\n', " ").chars().take(120).collect::<String>().into());
        }

        if app.get_mode() != "studio" {
            if self.studio.playing {
                self.studio_pause(app);
            }
        } else {
            self.advance(app);
        }

        // vẽ: mỗi lúc chỉ một khung đang chờ, xong mới gửi khung kế
        if self.studio.redraw && !self.studio.drawing {
            self.studio.redraw = false;
            self.studio.drawing = true;
            let (scene, t) = self.studio.film.scene_at(self.studio.time);
            let (w, h) = if self.studio.film.width > self.studio.film.height { (960, 540) } else { (540, 960) };
            let highlight = if self.studio.playing { 0 } else { self.studio.selected };
            let _ = self.studio.ask.send(Ask::Frame { film: Arc::new(self.studio.film.clone()), scene, t, w, h, mouths: self.studio.mouths.clone(), highlight });
        }

        if self.studio.drag.is_none() && self.studio.dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(800)) {
            self.save_film_now(app);
        }
        // Claude (hoặc người dùng) sửa file bên ngoài: nạp lại, vẫn hoàn tác được
        if self.studio.loaded && self.studio.checked_disk.elapsed() > Duration::from_secs(1) {
            self.studio.checked_disk = Instant::now();
            if let Some(name) = self.studio.awaiting.clone().filter(|_| !busy) {
                self.studio.awaiting = None;
                match media::load(&self.project, &name) {
                    Ok(_) => {
                        self.open_film(app, &name);
                        app.set_mode("studio".into());
                        // phim mới phải có tiếng liền: tạo giọng ngay, không bắt người dùng bấm thêm
                        if media::stale_lines(&self.project, &self.studio.film).is_empty() {
                            self.toast(app, "Claude đã viết xong phim. Bấm Phát để xem.", false);
                        } else {
                            self.studio_voices(app);
                        }
                    }
                    Err(x) => self.toast(app, format!("Claude chưa tạo được phim: {x}"), true),
                }
            }
            if !self.studio.name.is_empty() && self.studio.dirty.is_none() && self.studio.drag.is_none() {
                if let Ok(found) = media::load(&self.project, &self.studio.name) {
                    let text = found.to_json();
                    if text != self.studio.on_disk {
                        self.studio.on_disk = text;
                        if found != self.studio.film {
                            let before = std::mem::replace(&mut self.studio.film, found);
                            self.studio.history.push(before);
                            self.film_changed(app);
                            self.render_films(app);
                        }
                    }
                }
            }
        }
    }

    /// Ghi phim còn dang dở trước khi đóng app hoặc đổi dự án.
    pub fn flush_studio(&mut self, app: &App) {
        self.save_film_now(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bam_trung_muc_tren_cung() {
        let film = model::sample();
        let scene = &film.scenes[0];
        let (teacher, title) = (scene.items[0].id, scene.items[2].id);
        assert_eq!(hit(&film, 0, 1.0, 0.3, 0.7), Some(teacher));
        assert_eq!(hit(&film, 0, 1.0, 0.5, 0.12), Some(title));
        assert_eq!(hit(&film, 0, 0.1, 0.5, 0.12), None, "chữ chưa hiện thì không bấm được");
        assert_eq!(hit(&film, 0, 1.0, 0.99, 0.5), None);
        assert_eq!(hit(&film, 9, 1.0, 0.3, 0.7), None);
    }
}
