// Phần "công cụ" của State: Cắt (timeline một lớp), Phụ đề, Sửa chữ theo cảnh. Việc nặng chạy ở luồng nền.
use crate::cut::{self, Seg};
use crate::marks::fmt_time;
use crate::subs::{self, Line};
use crate::{App, Background, CutBlock, Pending, Selection, State, ToolRow, Tools, edit};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// Bản cắt đang dở của một video, giữ tới khi đóng app.
struct CutDraft {
    duration: f64,
    segs: Vec<Seg>,
    pick: usize,
    /// đoạn đang phát/đang đứng, để phân biệt khi các đoạn chồng thời gian
    head: usize,
    history: Vec<Vec<Seg>>,
}

impl CutDraft {
    fn new(duration: f64) -> Self {
        CutDraft { duration, segs: vec![(0.0, duration)], pick: 0, head: 0, history: Vec::new() }
    }
    fn edited(&self) -> bool {
        self.segs.len() != 1 || self.segs[0].0 > 0.01 || self.duration - self.segs[0].1 > 0.01
    }
}

enum Shown {
    Nothing,
    Subs(String),
    /// khoá video, mẫu, và mỗi dòng của bảng ứng với ô nào (None = dòng tên cảnh)
    Edit(String, edit::Template, Vec<Option<edit::Field>>),
    /// "Học từ clip": khoá video, tên mẫu, lời thoại dán vào
    Learn(String, String, String),
}

pub enum Done {
    Silences(String, Result<Vec<Seg>, String>),
    Transcribed(Selection, Result<Vec<Line>, String>),
    Fields(Selection, Result<Option<edit::Template>, String>),
    /// video mới trong exports/: khoá video nguồn, tên mới hoặc lỗi, câu báo xong; true = từ "Sửa chữ"
    Made(String, Result<String, String>, &'static str, bool),
    /// xuất file phụ đề .vtt: câu báo xong hoặc lỗi
    Vtt(Result<String, String>),
}

pub struct ToolState {
    /// (nhãn việc đang chạy, có đang render mẫu không). Mỗi lúc chỉ một việc.
    pub job: Option<(String, bool)>,
    cut_open: bool,
    cuts: HashMap<String, CutDraft>,
    shown: Shown,
    subs: HashMap<String, Vec<Line>>,
    /// khoá video -> (khoá ô -> giá trị mới)
    edits: HashMap<String, HashMap<String, String>>,
    rows: Rc<VecModel<ToolRow>>,
}

impl ToolState {
    pub fn new() -> Self {
        ToolState { job: None, cut_open: false, cuts: HashMap::new(), shown: Shown::Nothing, subs: HashMap::new(), edits: HashMap::new(), rows: Rc::default() }
    }
}

fn key_of(sel: &Selection) -> String {
    format!("{}/{}", sel.root, sel.rel)
}

const INSTALL_NOTE: &str = "Lần đầu cần tải khoảng 720 MB: faster-whisper (từ PyPI) và mô hình small (từ Hugging Face). Nếu máy chưa có Python 3.12, công cụ uv có thể tải thêm. Tải xong thì nhận giọng chạy trên máy, video không gửi đi đâu.";
const SUBS_NOTE: &str = "Máy nghe tiếng Việt vẫn sai, có khi sai thành từ rất khó nghe. Đọc hết từng dòng trước khi gắn. Xoá trắng một dòng để bỏ dòng đó. Bấm mốc giờ để nghe lại.";
const EDIT_NOTE: &str = "Ô có 🔊 được đọc thành tiếng: đổi thì giọng được tạo lại. Video cũ giữ nguyên, kết quả lưu thành bản mới. Bấm tên cảnh để xem cảnh đó.";

impl State {
    pub fn init_tools(&mut self, app: &App) {
        app.global::<Tools>().set_rows(ModelRc::from(self.tools.rows.clone()));
    }

    /// Đổi video khác: đóng thanh cắt và bảng công cụ. Bản nháp vẫn giữ theo từng video.
    pub fn close_tools(&mut self, app: &App) {
        self.tools.cut_open = false;
        self.tools.shown = Shown::Nothing;
        let t = app.global::<Tools>();
        t.set_cut_open(false);
        t.set_cut_head(-1.0);
        t.set_panel("".into());
        self.tools.rows.set_vec(Vec::new());
    }

    /// Đóng riêng bảng Phụ đề / Sửa chữ, giữ nguyên thanh cắt.
    pub fn close_panel(&mut self, app: &App) {
        if let Some(e) = self.engine.as_mut() {
            e.stop_segments();
        }
        self.tools.shown = Shown::Nothing;
        app.global::<Tools>().set_panel("".into());
        self.tools.rows.set_vec(Vec::new());
    }

    /// Video (có hình) đang mở trong trình xem.
    fn current_video(&self) -> Option<(Selection, String, PathBuf)> {
        let sel = self.selected.clone()?;
        self.engine.as_ref().filter(|e| e.info.has_video())?;
        let path = self.project.join(sel.root).join(&sel.rel);
        let key = key_of(&sel);
        Some((sel, key, path))
    }

    fn viewing(&self, key: &str) -> bool {
        self.current_video().is_some_and(|(_, k, _)| k == key)
    }

    pub(crate) fn start_job(&mut self, app: &App, label: &str, template: bool) -> bool {
        if let Some((running, _)) = &self.tools.job {
            let text = format!("Đang bận: {running} Chờ xong đã.");
            self.toast(app, text, true);
            return false;
        }
        self.tools.job = Some((label.to_string(), template));
        app.global::<Tools>().set_job(label.into());
        true
    }

    /// Cập nhật dòng chữ của việc đang chạy (phần trăm xuất video).
    pub(crate) fn set_job_text(&mut self, app: &App, label: String) {
        if let Some(job) = self.tools.job.as_mut() {
            app.global::<Tools>().set_job(label.as_str().into());
            job.0 = label;
        }
    }

    pub(crate) fn end_job(&mut self, app: &App) {
        self.tools.job = None;
        app.global::<Tools>().set_job("".into());
    }

    fn spawn_tool(&self, work: impl FnOnce() -> Done + Send + 'static) {
        let tx = self.background.0.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Background::Tool(work()));
        });
    }

    // ---------- Cắt ----------
    fn draft(&mut self) -> Option<&mut CutDraft> {
        if !self.tools.cut_open {
            return None;
        }
        let (_, key, _) = self.current_video()?;
        self.tools.cuts.get_mut(&key)
    }

    pub fn toggle_cut(&mut self, app: &App) {
        if self.tools.cut_open {
            self.tools.cut_open = false;
            if let Some(e) = self.engine.as_mut() {
                e.stop_segments();
            }
            app.global::<Tools>().set_cut_open(false);
            return;
        }
        let Some((_, key, _)) = self.current_video() else { return };
        let Some(duration) = self.engine.as_ref().map(|e| e.info.duration) else { return };
        // video bị thay bằng bản khác độ dài thì bản nháp cũ không còn đúng
        if self.tools.cuts.get(&key).is_none_or(|d| (d.duration - duration).abs() > 0.05) {
            self.tools.cuts.insert(key, CutDraft::new(duration));
        }
        self.tools.cut_open = true;
        app.global::<Tools>().set_cut_open(true);
        self.render_cut(app);
    }

    fn render_cut(&mut self, app: &App) {
        let Some(d) = self.draft() else { return };
        let total = cut::total(&d.segs);
        let blocks: Vec<CutBlock> = d
            .segs
            .iter()
            .enumerate()
            .map(|(i, &(a, b))| CutBlock { label: fmt_time(b - a).into(), from: (cut::total(&d.segs[..i]) / total) as f32, len: ((b - a) / total) as f32, selected: i == d.pick })
            .collect();
        let t = app.global::<Tools>();
        t.set_cut_blocks(ModelRc::new(VecModel::from(blocks)));
        t.set_cut_info(format!("{} đoạn · còn {} (gốc {})", d.segs.len(), fmt_time(total), fmt_time(d.duration)).into());
        t.set_can_delete(d.segs.len() > 1);
        t.set_can_left(d.pick > 0);
        t.set_can_right(d.pick + 1 < d.segs.len());
        t.set_can_undo(!d.history.is_empty());
        t.set_can_export(d.edited());
    }

    fn pause(&mut self, app: &App) {
        self.engine_do(app, |e| {
            e.stop_segments();
            e.set_playing(false)
        });
    }

    fn change_cut(&mut self, app: &App, segs: Vec<Seg>, pick: usize) {
        self.pause(app);
        if let Some(d) = self.draft() {
            let old = std::mem::replace(&mut d.segs, segs);
            d.history.push(old);
            if d.history.len() > 100 {
                d.history.remove(0);
            }
            d.pick = pick.min(d.segs.len().saturating_sub(1));
            d.head = d.pick;
        }
        self.render_cut(app);
    }

    /// Phát / dừng. Khi đang cắt thì phát theo đúng thứ tự các đoạn trên timeline.
    pub fn toggle_play(&mut self, app: &App) {
        let plan = match (self.engine.as_ref().map(|e| (e.playing, e.shown)), self.draft()) {
            (Some((false, at)), Some(d)) => Some(cut::play_from(&d.segs, at, d.head)),
            _ => None,
        };
        self.engine_do(app, |e| match plan {
            Some(segments) => e.play_segments(segments),
            None => {
                e.stop_segments();
                e.set_playing(!e.playing)
            }
        });
    }

    pub fn cut_play(&mut self, app: &App) {
        let Some(segments) = self.draft().map(|d| {
            d.head = 0;
            d.segs.clone()
        }) else {
            return;
        };
        self.engine_do(app, |e| e.play_segments(segments));
    }

    pub fn cut_click(&mut self, app: &App, fraction: f32) {
        let Some(t) = self.draft().and_then(|d| {
            let (i, t) = cut::at_fraction(&d.segs, fraction as f64)?;
            (d.pick, d.head) = (i, i);
            Some(t)
        }) else {
            return;
        };
        self.engine_do(app, |e| {
            e.stop_segments();
            e.set_playing(false)?;
            e.seek(t)
        });
        self.render_cut(app);
    }

    pub fn cut_split(&mut self, app: &App) {
        let Some(at) = self.engine.as_ref().map(|e| e.shown) else { return };
        let Some(d) = self.draft() else { return };
        let next = cut::index_at(&d.segs, at, d.head).and_then(|i| cut::split(&d.segs, i, at).map(|s| (s, i + 1)));
        match next {
            Some((segs, pick)) => self.change_cut(app, segs, pick),
            None => self.toast(app, "Đưa vạch phát vào giữa một đoạn rồi mới tách được.", true),
        }
    }

    pub fn cut_delete(&mut self, app: &App) {
        let Some(d) = self.draft().filter(|d| d.segs.len() > 1) else { return };
        let (mut segs, pick) = (d.segs.clone(), d.pick);
        segs.remove(pick);
        self.change_cut(app, segs, pick);
    }

    pub fn cut_shift(&mut self, app: &App, dir: i32) {
        let Some(d) = self.draft() else { return };
        if let Some(segs) = cut::shift(&d.segs, d.pick, dir) {
            let pick = d.pick.saturating_add_signed(dir as isize);
            self.change_cut(app, segs, pick);
        }
    }

    pub fn cut_undo(&mut self, app: &App) {
        if self.draft().is_none_or(|d| d.history.is_empty()) {
            return;
        }
        self.pause(app);
        if let Some(d) = self.draft() {
            if let Some(segs) = d.history.pop() {
                d.segs = segs;
                d.pick = d.pick.min(d.segs.len() - 1);
                d.head = d.pick;
            }
        }
        self.render_cut(app);
    }

    pub fn cut_silence(&mut self, app: &App, duration_choice: i32, noise_choice: i32) {
        if !self.tools.cut_open {
            return;
        }
        let Some((_, key, path)) = self.current_video() else { return };
        let min = [0.4, 0.6, 1.0][duration_choice.clamp(0, 2) as usize];
        let db = [-40.0, -34.0, -28.0][noise_choice.clamp(0, 2) as usize];
        if self.start_job(app, "Đang dò khoảng lặng…", false) {
            self.spawn_tool(move || Done::Silences(key, cut::silences(&path, db, min)));
        }
    }

    pub fn cut_export(&mut self, app: &App) {
        let Some((_, key, path)) = self.current_video() else { return };
        let Some(segs) = self.draft().filter(|d| d.edited()).map(|d| d.segs.clone()) else { return };
        if self.start_job(app, "Đang xuất bản cắt, đừng đóng app…", false) {
            let exports = self.root("exports");
            self.spawn_tool(move || Done::Made(key, cut::export(&exports, &path, &segs), "Video gốc giữ nguyên.", false));
        }
    }

    // ---------- Phụ đề ----------
    pub fn open_subs(&mut self, app: &App) {
        let Some((sel, key, path)) = self.current_video() else { return };
        self.pause(app);
        if self.tools.subs.contains_key(&key) {
            return self.show_subs(app, &key);
        }
        if self.start_job(app, "Đang nhận giọng trên máy… (video càng dài càng lâu)", false) {
            let project = self.project.clone();
            self.spawn_tool(move || Done::Transcribed(sel, subs::transcribe(&project, &path)));
        }
    }

    pub fn install_stt(&mut self, app: &App, sel: Selection) {
        let path = self.project.join(sel.root).join(&sel.rel);
        if self.start_job(app, "Đang tải và cài bộ nhận giọng, có thể hơn 10 phút. Đừng đóng app.", false) {
            let project = self.project.clone();
            self.spawn_tool(move || {
                let result = subs::setup(&project).and_then(|()| subs::transcribe(&project, &path));
                Done::Transcribed(sel, result)
            });
        }
    }

    pub fn retranscribe(&mut self, app: &App, sel: Selection) {
        if !self.viewing(&key_of(&sel)) {
            return;
        }
        self.tools.subs.remove(&key_of(&sel));
        self.close_tools(app);
        self.open_subs(app);
    }

    fn show_panel(&mut self, app: &App, kind: &str, title: &str, note: &str, extra: &str, ok: &str, rows: Vec<ToolRow>) {
        let t = app.global::<Tools>();
        t.set_title(title.into());
        t.set_note(note.into());
        t.set_extra_label(extra.into());
        t.set_ok_label(ok.into());
        self.tools.rows.set_vec(rows);
        t.set_panel(kind.into());
    }

    fn show_subs(&mut self, app: &App, key: &str) {
        let Some(lines) = self.tools.subs.get(key) else { return };
        let rows = lines.iter().map(|l| ToolRow { kind: "line".into(), label: fmt_time(l.a).into(), value: l.text.as_str().into() }).collect();
        self.tools.shown = Shown::Subs(key.to_string());
        self.show_panel(app, "subs", "Xem và sửa phụ đề", SUBS_NOTE, "Nhận lại từ đầu", "Gắn vào video", rows);
    }

    // ---------- Học từ clip ----------
    pub fn open_learn(&mut self, app: &App) {
        let Some((_, key, _)) = self.current_video().filter(|(s, _, _)| s.root == "library") else { return };
        self.pause(app);
        let row = |kind: &str, label: &str| ToolRow { kind: kind.into(), label: label.into(), value: "".into() };
        let rows = vec![row("field", "Tên mẫu, ví dụ: hoi-dap-nhanh (không bắt buộc)"), row("area", "Lời thoại của clip, dán nếu có. Claude không nghe được âm thanh nên cần bạn dán mới hiểu phần nói.")];
        self.tools.shown = Shown::Learn(key, String::new(), String::new());
        self.show_panel(app, "learn", "Rút kịch bản mẫu từ clip này", "Claude xem khung hình, nhịp cắt và bố cục rồi viết thành khung kịch bản mẫu để bạn đổ nội dung của mình vào. Không sao chép lời thoại, chữ hay hình của clip gốc.", "", "Nhờ Claude", rows);
    }

    // ---------- Sửa chữ ----------
    pub fn open_edit(&mut self, app: &App) {
        let Some((sel, _, path)) = self.current_video().filter(|(s, _, _)| s.root == "exports") else { return };
        if self.side.run.is_some() {
            return self.toast(app, "Claude đang làm việc, chờ xong rồi mới sửa.", true);
        }
        self.pause(app);
        if self.start_job(app, "Đang đọc mẫu sửa chữ…", false) {
            let project = self.project.clone();
            self.spawn_tool(move || Done::Fields(sel, edit::fields(&project, &path)));
        }
    }

    fn show_edit(&mut self, app: &App, key: &str, template: edit::Template) {
        let changed = self.tools.edits.get(key);
        let (mut rows, mut refs) = (Vec::new(), Vec::new());
        for scene in &template.scenes {
            rows.push(ToolRow { kind: "head".into(), label: scene.name.as_str().into(), value: "".into() });
            refs.push(None);
            for f in &scene.fields {
                let value = changed.and_then(|c| c.get(&f.key)).unwrap_or(&f.value);
                rows.push(ToolRow { kind: if f.image { "image" } else { "field" }.into(), label: f.label.as_str().into(), value: value.as_str().into() });
                refs.push(Some(f.clone()));
            }
        }
        self.tools.shown = Shown::Edit(key.to_string(), template, refs);
        self.show_panel(app, "edit", "Sửa chữ theo cảnh", EDIT_NOTE, "", "Render bản mới", rows);
    }

    fn set_edit(&mut self, video: &str, field: &edit::Field, value: &str) {
        let changes = self.tools.edits.entry(video.to_string()).or_default();
        if value.trim() == field.value {
            changes.remove(&field.key);
        } else {
            changes.insert(field.key.clone(), value.trim().to_string());
        }
    }

    pub fn row_edit(&mut self, i: usize, value: &str) {
        match &mut self.tools.shown {
            Shown::Subs(key) => {
                if let Some(line) = self.tools.subs.get_mut(key).and_then(|l| l.get_mut(i)) {
                    line.text = value.to_string();
                }
            }
            Shown::Edit(key, _, refs) => {
                if let Some(Some(field)) = refs.get(i) {
                    let (key, field) = (key.clone(), field.clone());
                    self.set_edit(&key, &field, value);
                }
            }
            Shown::Learn(_, name, transcript) => match i {
                0 => *name = value.to_string(),
                _ => *transcript = value.to_string(),
            },
            Shown::Nothing => return,
        }
        // giữ model khớp chữ đang gõ: cuộn đi rồi quay lại ô vẫn đúng
        if let Some(mut row) = self.tools.rows.row_data(i) {
            row.value = value.into();
            self.tools.rows.set_row_data(i, row);
        }
    }

    pub fn row_head(&mut self, app: &App, i: usize) {
        match &self.tools.shown {
            // nghe đúng dòng đó rồi dừng
            Shown::Subs(key) => {
                if let Some(&Line { a, b, .. }) = self.tools.subs.get(key).and_then(|l| l.get(i)) {
                    self.engine_do(app, |e| e.play_segments(vec![(a, b)]));
                }
            }
            Shown::Edit(..) => {
                let Some(name) = self.tools.rows.row_data(i).map(|r| r.label) else { return };
                if let Some(start) = self.scenes.iter().find(|s| name == s.name.as_str()).map(|s| s.start) {
                    self.engine_do(app, |e| {
                        e.stop_segments();
                        e.set_playing(false)?;
                        e.seek(start + 0.001)
                    });
                }
            }
            Shown::Learn(..) | Shown::Nothing => {}
        }
    }

    pub fn row_pick(&mut self, i: usize) {
        let Shown::Edit(video, _, refs) = &self.tools.shown else { return };
        let Some(Some(field)) = refs.get(i) else { return };
        let (video, key, tx) = (video.clone(), field.key.clone(), self.background.0.clone());
        std::thread::spawn(move || {
            if let Some(file) = rfd::FileDialog::new().set_title("Chọn hình").add_filter("Hình", &["svg", "png", "jpg", "jpeg", "webp"]).pick_file() {
                let _ = tx.send(Background::PickedImage(video, key, file));
            }
        });
    }

    pub fn picked_image(&mut self, video: String, key: String, file: PathBuf) {
        let Shown::Edit(shown, _, refs) = &self.tools.shown else { return };
        if *shown != video {
            return;
        }
        if let Some(i) = refs.iter().position(|f| f.as_ref().is_some_and(|f| f.key == key)) {
            self.row_edit(i, &file.to_string_lossy());
        }
    }

    pub fn panel_extra(&mut self, app: &App) {
        if matches!(self.tools.shown, Shown::Subs(_)) {
            if let Some((sel, _, _)) = self.current_video() {
                self.ask(app, Pending::Retranscribe(sel), "confirm", "Nhận lại từ đầu?".into(), "Các dòng bạn đã sửa của video này sẽ bị thay bằng kết quả mới.", "", "Nhận lại");
            }
        }
    }

    pub fn panel_vtt(&mut self, app: &App) {
        let Some((_, video, path)) = self.current_video() else { return };
        let Shown::Subs(key) = &self.tools.shown else { return };
        if *key != video {
            return;
        }
        let lines = subs::kept(self.tools.subs.get(key).map_or(&[][..], Vec::as_slice));
        if lines.is_empty() {
            return self.toast(app, "Không còn dòng nào để xuất.", true);
        }
        if self.start_job(app, "Đang xuất VTT và nhờ Claude dịch tiếng Anh…", false) {
            let exports = self.root("exports");
            self.spawn_tool(move || Done::Vtt(subs::export_vtt(&exports, &path, &lines)));
        }
    }

    pub fn panel_ok(&mut self, app: &App) {
        let Some((_, video, path)) = self.current_video() else { return };
        match &self.tools.shown {
            Shown::Subs(key) if *key == video => {
                let lines = subs::kept(self.tools.subs.get(key).map_or(&[][..], Vec::as_slice));
                if lines.is_empty() {
                    return self.toast(app, "Không còn dòng nào để gắn.", true);
                }
                if self.start_job(app, "Đang gắn phụ đề vào video…", false) {
                    self.close_tools(app);
                    let exports = self.root("exports");
                    self.spawn_tool(move || Done::Made(video, subs::export(&exports, &path, &lines), "Kèm file .srt, video gốc giữ nguyên.", false));
                }
            }
            Shown::Edit(key, template, _) if *key == video => {
                let changes: Vec<(String, String)> = self.tools.edits.get(key).into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())).collect();
                let template = template.project.clone();
                if changes.is_empty() {
                    return self.toast(app, "Chưa đổi gì.", false);
                }
                if self.side.run.is_some() {
                    return self.toast(app, "Claude đang làm việc, chờ xong rồi mới sửa (tránh hai bên ghi cùng một file).", true);
                }
                if self.start_job(app, "Đang render bản mới (1–6 phút). Đừng đóng app.", true) {
                    self.close_tools(app);
                    let project = self.project.clone();
                    self.spawn_tool(move || Done::Made(video, edit::apply(&project, &template, &path, &changes), "Bản cũ giữ nguyên.", true));
                }
            }
            Shown::Learn(key, name, transcript) if *key == video => {
                let Some(rel) = self.selected.as_ref().map(|s| s.rel.clone()) else { return };
                let prompt = crate::scripts::learn_prompt(&rel, name.trim(), transcript.trim());
                if self.ask_claude(app, prompt, format!("Rút kịch bản mẫu từ clip: {rel}")) {
                    self.close_panel(app);
                }
            }
            _ => {}
        }
    }

    // ---------- Việc nền xong ----------
    pub fn tool_done(&mut self, app: &App, done: Done) {
        self.end_job(app);
        match done {
            Done::Silences(_, Err(x)) => self.toast(app, x, true),
            Done::Silences(key, Ok(found)) => {
                if !self.viewing(&key) {
                    return;
                }
                let Some(d) = self.draft() else { return };
                let next = cut::remove_silences(&d.segs, &found);
                let saving = cut::total(&d.segs) - cut::total(&next);
                if next.is_empty() {
                    self.toast(app, "Với mức này thì cả video bị coi là lặng. Chọn \"rất yên tĩnh\".", true);
                } else if saving < 0.1 {
                    self.toast(app, "Không thấy khoảng lặng nào đủ dài với mức đã chọn.", false);
                } else {
                    self.change_cut(app, next, 0);
                    self.toast(app, format!("Đã bỏ {saving:.1} giây lặng. Bấm \"Xem từ đầu\" để nghe lại, không ưng thì Hoàn tác."), false);
                }
            }
            Done::Transcribed(sel, Err(x)) if x == subs::NOT_INSTALLED => {
                if self.viewing(&key_of(&sel)) && app.get_dialog().is_empty() {
                    self.ask(app, Pending::InstallStt(sel), "confirm", "Cài bộ nhận giọng?".into(), INSTALL_NOTE, "", "Tải và cài");
                }
            }
            Done::Transcribed(_, Err(x)) => self.toast(app, x, true),
            Done::Transcribed(_, Ok(lines)) if lines.is_empty() => self.toast(app, "Không nghe thấy lời nói nào trong video này.", true),
            Done::Transcribed(sel, Ok(lines)) => {
                let key = key_of(&sel);
                self.tools.subs.insert(key.clone(), lines);
                if self.viewing(&key) {
                    self.show_subs(app, &key);
                } else {
                    self.toast(app, format!("Đã nhận xong. Chọn lại {} rồi bấm \"Phụ đề\" để sửa.", sel.rel), false);
                }
            }
            Done::Fields(_, Err(x)) => self.toast(app, x, true),
            Done::Fields(_, Ok(None)) => self.toast(app, "Video này chưa có mẫu sửa chữ. Dùng \"Đánh dấu\" để nhờ Claude sửa.", false),
            Done::Fields(sel, Ok(Some(template))) => {
                let key = key_of(&sel);
                if self.viewing(&key) {
                    self.show_edit(app, &key, template);
                }
            }
            Done::Vtt(Ok(said)) => self.toast(app, said, false),
            Done::Vtt(Err(x)) => self.toast(app, x, true),
            Done::Made(_, Err(x), _, _) => self.toast(app, x, true),
            Done::Made(source, Ok(name), note, from_template) => {
                if from_template {
                    self.tools.edits.remove(&source);
                }
                // đừng để lượt Claude đang chạy tưởng đây là video nó vừa dựng
                self.side.exports_before.insert(name.clone());
                let still_there = self.viewing(&source);
                self.load(app);
                if still_there {
                    self.select(app, Some(Selection { root: "exports", rel: name.clone() }));
                    self.render(app);
                }
                self.toast(app, format!("Xong: {name}. {note}"), false);
            }
        }
    }

    /// Gọi liên tục: vạch phát trên thanh cắt.
    pub fn tick_tools(&mut self, app: &App) {
        let Some(at) = self.engine.as_ref().map(|e| e.shown) else { return };
        let Some(d) = self.draft() else { return };
        let head = match cut::index_at(&d.segs, at, d.head) {
            Some(i) => {
                d.head = i;
                cut::fraction_of(&d.segs, i, at) as f32
            }
            None => -1.0,
        };
        let t = app.global::<Tools>();
        if (t.get_cut_head() - head).abs() > 0.0005 {
            t.set_cut_head(head);
        }
    }
}
