// Phần "cột phải" của State: đánh dấu, khung chat Claude, giọng đọc, tỉ lệ khung hình.
use crate::engine::Engine;
use crate::marks::{self, Mark};
use crate::{App, Background, ChatItem, MarkRow, Pending, Selection, Side, State, Tick, VoiceRow, claude};
use serde_json::{Value, json};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

/// 5 giọng đã duyệt (phải khớp project_claude.md của app Tauri); giọng đầu là mặc định.
const VOICES: [(&str, &str); 5] = [("Ngọc Linh", "Nữ"), ("Trúc Ly", "Nữ"), ("Ngọc Huyền", "Nữ"), ("Demo Lecture", "Nam"), ("Demo TikTok", "Nam")];
const CHAT_LIMIT: usize = 400;

pub struct Settings {
    pub session: String,
    pub voice: String,
    pub ratio: String,
}

/// Cài đặt của cột phải, để trong dự án vì phiên Claude gắn với thư mục dự án (và bản thử không đụng dữ liệu thật).
fn settings_path(project: &Path) -> PathBuf {
    project.join(".studio/slint.json")
}

fn valid_voice(name: &str) -> &str {
    if name == "auto" || VOICES.iter().any(|(x, _)| *x == name) { name } else { VOICES[0].0 }
}

pub fn parse_settings(text: &str) -> Settings {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    Settings {
        session: v["session"].as_str().unwrap_or("").to_string(),
        voice: valid_voice(v["voice"].as_str().unwrap_or("")).to_string(),
        ratio: match v["ratio"].as_str() { Some("16:9") => "16:9", Some("9:16") => "9:16", _ => "" }.to_string(),
    }
}

pub struct SideState {
    pub run: Option<claude::Run>,
    settings: Settings,
    marks: Vec<Mark>,
    frames: HashMap<String, slint::Image>,
    mark_rows: Rc<VecModel<MarkRow>>,
    chat: Rc<VecModel<ChatItem>>,
    auto_fixed: bool,
    pub exports_before: HashSet<String>,
    /// Video vừa dựng xong, đang chờ đo âm lượng để quyết định có phải nhờ thêm tiếng không
    check_sound: Option<PathBuf>,
    pub preview: Option<Engine>,
    /// âm thanh của video đang xem và các mục người dùng bấm "Bỏ"
    pub sounds: Vec<crate::sounds::Clip>,
    pub removed: HashSet<usize>,
    /// (độ dài, hình sóng) theo đúng thứ tự `sounds`, đo ở luồng nền
    pub waves: Vec<(f64, slint::Image)>,
}

impl SideState {
    pub fn new(project: &Path) -> Self {
        SideState {
            run: None,
            settings: parse_settings(&std::fs::read_to_string(settings_path(project)).unwrap_or_default()),
            marks: Vec::new(),
            frames: HashMap::new(),
            mark_rows: Rc::default(),
            chat: Rc::default(),
            auto_fixed: false,
            exports_before: HashSet::new(),
            check_sound: None,
            preview: None,
            sounds: Vec::new(),
            removed: HashSet::new(),
            waves: Vec::new(),
        }
    }
}

/// Âm lượng trung bình (dB) theo ffmpeg volumedetect; None nếu không đo được.
pub fn loudness(path: &Path) -> Option<f64> {
    let mut c = Command::new("ffmpeg");
    c.args(["-hide_banner", "-nostats", "-i"]).arg(path).args(["-af", "volumedetect", "-vn", "-f", "null", "-"]).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    parse_loudness(&String::from_utf8_lossy(&c.output().ok()?.stderr))
}

pub fn parse_loudness(log: &str) -> Option<f64> {
    log.lines().find_map(|l| l.split("mean_volume:").nth(1))?.trim().trim_end_matches("dB").trim().parse().ok()
}

/// Có tiếng nhưng dưới -50 dB vẫn coi như câm.
const SILENT_DB: f64 = -50.0;

impl State {
    fn save_settings(&mut self, app: &App) {
        let s = &self.side.settings;
        let text = json!({ "session": s.session, "voice": s.voice, "ratio": s.ratio }).to_string();
        let path = settings_path(&self.project);
        let saved = std::fs::create_dir_all(self.project.join(".studio")).and_then(|()| std::fs::write(path, text));
        if saved.is_err() {
            self.toast(app, "Không lưu được cài đặt của cột phải.", true);
        }
    }

    pub fn init_side(&mut self, app: &App) {
        let side = app.global::<Side>();
        side.set_marks(ModelRc::from(self.side.mark_rows.clone()));
        side.set_chat(ModelRc::from(self.side.chat.clone()));
        side.set_ratio(self.side.settings.ratio.as_str().into());
        self.render_voices(app);
    }

    // ---------- Giọng đọc, tỉ lệ ----------
    fn render_voices(&self, app: &App) {
        let chosen = &self.side.settings.voice;
        let mut rows: Vec<VoiceRow> = VOICES.iter().map(|(n, g)| VoiceRow { name: (*n).into(), label: (*n).into(), hint: (*g).into(), selected: chosen == n }).collect();
        rows.push(VoiceRow { name: "auto".into(), label: "Tự chọn".into(), hint: "Claude chọn theo nội dung".into(), selected: chosen == "auto" });
        let side = app.global::<Side>();
        side.set_voices(ModelRc::new(VecModel::from(rows)));
        side.set_voice_label(if chosen == "auto" { "Tự chọn" } else { chosen.as_str() }.into());
    }

    pub fn pick_voice(&mut self, app: &App, name: String) {
        let voice = valid_voice(&name).to_string();
        let changed = self.side.settings.voice != voice;
        self.side.settings.voice = voice.clone();
        self.save_settings(app);
        self.render_voices(app);
        app.global::<Side>().set_voices_open(false);
        self.toast(app, if voice == "auto" { "Claude sẽ tự chọn giọng theo nội dung".to_string() } else { format!("Đã chọn giọng: {voice}") }, false);
        // đang xem một video đã dựng mà đổi giọng: dựng lại bằng giọng mới (bản cũ vẫn giữ)
        let watching = self.selected.clone().filter(|s| s.root == "exports" && self.watching_video());
        if let Some(sel) = watching.filter(|_| changed && voice != "auto") {
            self.side.auto_fixed = false;
            self.send(app, marks::voice_change_prompt(&sel.rel, &voice), format!("Đổi giọng sang {voice}: {}", sel.rel));
        }
    }

    pub fn pick_ratio(&mut self, app: &App, ratio: String) {
        // bấm lại nút đang bật = bỏ chọn
        let ratio = if ratio == self.side.settings.ratio { String::new() } else if ratio == "16:9" { ratio } else { "9:16".into() };
        self.side.settings.ratio = ratio.clone();
        app.global::<Side>().set_ratio(ratio.as_str().into());
        self.save_settings(app);
        let text = match ratio.as_str() {
            "" => "Chưa chọn khung hình: Claude tự chọn theo ý tưởng".to_string(),
            r => format!("Video sẽ dựng khung {r} ({})", if r == "16:9" { "ngang" } else { "dọc" }),
        };
        self.toast(app, text, false);
    }

    /// Nghe thử một giọng: tạo mẫu bằng tts.py ở lần đầu (có thể mất vài chục giây) rồi dùng lại.
    pub fn play_voice(&mut self, app: &App, name: String) {
        let side = app.global::<Side>();
        if !side.get_voice_loading().is_empty() || !VOICES.iter().any(|(n, _)| *n == name) {
            return;
        }
        let out = self.project.join(".studio/tts/samples").join(format!("{name}.wav"));
        if out.is_file() {
            return self.play_sample(app, &out);
        }
        side.set_voice_loading(name.as_str().into());
        let (project, tx) = (self.project.clone(), self.background.0.clone());
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(project.join(".studio/tts/samples"));
            let mut last = String::new();
            for py in crate::studio_media::voice_pythons(&project) {
                let mut c = Command::new(py);
                c.current_dir(&project).args([".studio/tts/tts.py", "--voice", &name, "--text", "Xin chào các bạn, mình là giọng đọc của video hôm nay.", "--out"]).arg(&out).stdin(Stdio::null());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    c.creation_flags(0x0800_0000);
                }
                match c.output() {
                    Ok(_) if out.is_file() => break,
                    Ok(o) => last = String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("").to_string(),
                    Err(x) => last = x.to_string(),
                }
            }
            let result = if out.is_file() { Ok(out) } else { Err(format!("Không tạo được mẫu giọng \"{name}\": {last}")) };
            let _ = tx.send(Background::Sample(result));
        });
    }

    pub fn play_sample(&mut self, app: &App, path: &Path) {
        if let Some(e) = self.engine.as_mut() {
            let result = e.set_playing(false);
            self.report(app, result);
        }
        let opened = Engine::open(path, self.device.clone()).and_then(|mut e| e.set_playing(true).map(|()| e));
        match opened {
            Ok(e) => self.side.preview = Some(e),
            Err(x) => self.toast(app, x, true),
        }
    }

    // ---------- Đánh dấu ----------
    pub fn refresh_marks(&mut self, app: &App) {
        match marks::list(&self.project) {
            Ok(list) => self.side.marks = list,
            Err(x) => {
                self.side.marks.clear();
                self.toast(app, x, true);
            }
        }
        self.render_marks(app);
    }

    fn current_marks(&self) -> Vec<Mark> {
        let Some(sel) = &self.selected else { return Vec::new() };
        let mut list: Vec<Mark> = self.side.marks.iter().filter(|m| m.root == sel.root && m.file == sel.rel).cloned().collect();
        list.sort_by(|a, b| a.t.total_cmp(&b.t));
        list
    }

    fn watching_video(&self) -> bool {
        self.engine.as_ref().is_some_and(|e| e.info.has_video())
    }

    fn render_marks(&mut self, app: &App) {
        let list = self.current_marks();
        let rows: Vec<MarkRow> = list
            .iter()
            .map(|m| {
                let frame = m.frame.as_ref().and_then(|f| {
                    if let Some(img) = self.side.frames.get(f) {
                        return Some(img.clone());
                    }
                    let img = slint::Image::load_from_path(&marks::frame_path(&self.project, f)?).ok()?;
                    self.side.frames.insert(f.clone(), img.clone());
                    Some(img)
                });
                MarkRow {
                    id: m.id.as_str().into(),
                    time: marks::fmt_time(m.t).into(),
                    status: m.status.as_str().into(),
                    status_label: marks::status_label(&m.status).into(),
                    note: m.note.as_str().into(),
                    scene: marks::scene_at(&self.scenes, m.t).map(|s| s.name.clone()).unwrap_or_default().into(),
                    has_frame: frame.is_some(),
                    frame: frame.unwrap_or_default(),
                }
            })
            .collect();
        let side = app.global::<Side>();
        side.set_marks_empty(
            if !self.watching_video() {
                "Chọn một video để đánh dấu. Xem video, gặp chỗ chưa ổn thì bấm M. Ảnh khung hình được lưu kèm để Claude xem."
            } else if rows.is_empty() {
                "Chưa có đánh dấu nào. Dừng ở chỗ chưa ổn rồi bấm M. Ghi chú ngắn là đủ, ví dụ “chữ che mặt”."
            } else {
                ""
            }
            .into(),
        );
        side.set_open_count(list.iter().filter(|m| m.status == "open").count() as i32);
        side.set_ticks(ModelRc::new(VecModel::from(list.iter().map(|m| Tick { t: m.t as f32, done: m.status == "done" }).collect::<Vec<_>>())));
        // luôn dựng lại danh sách: ô ghi chú giữ chữ đang gõ nên không được dùng lại cho đánh dấu khác
        self.side.mark_rows.set_vec(rows);
    }

    pub fn add_mark(&mut self, app: &App) {
        if !self.watching_video() {
            return;
        }
        let (Some(sel), Some(engine)) = (self.selected.clone(), self.engine.as_mut()) else { return };
        engine.stop_segments();
        let paused = engine.set_playing(false);
        let t = engine.shown;
        self.report(app, paused);
        let added = marks::add(&self.project, sel.root, &sel.rel, t).map(|_| ());
        if self.report(app, added) {
            app.global::<Side>().set_tab("marks".into());
        }
        self.refresh_marks(app);
    }

    pub fn mark_seek(&mut self, app: &App, id: &str) {
        let Some(t) = self.side.marks.iter().find(|m| m.id == id).map(|m| m.t) else { return };
        self.engine_do(app, |e| {
            e.stop_segments();
            e.set_playing(false)?;
            e.seek(t)
        });
    }

    pub fn mark_note(&mut self, app: &App, id: &str, note: &str) {
        let saved = marks::update(&self.project, id, "note", note);
        if self.report(app, saved) {
            if let Some(m) = self.side.marks.iter_mut().find(|m| m.id == id) {
                m.note = note.to_string();
            }
            // giữ model khớp chữ đang gõ: đổi tab rồi quay lại vẫn đúng
            let rows = &self.side.mark_rows;
            if let Some((i, mut row)) = (0..rows.row_count()).filter_map(|i| Some((i, rows.row_data(i)?))).find(|(_, r)| r.id == id) {
                row.note = note.into();
                rows.set_row_data(i, row);
            }
        }
    }

    pub fn mark_done(&mut self, app: &App, id: &str) {
        let Some(done) = self.side.marks.iter().find(|m| m.id == id).map(|m| m.status == "done") else { return };
        let saved = marks::update(&self.project, id, "status", if done { "open" } else { "done" });
        self.report(app, saved);
        self.refresh_marks(app);
    }

    pub fn mark_delete(&mut self, app: &App, id: &str) {
        let removed = marks::remove(&self.project, id);
        self.report(app, removed);
        self.refresh_marks(app);
    }

    pub fn send_marks(&mut self, app: &App) {
        let Some(sel) = self.selected.clone() else { return };
        if self.side.run.is_some() {
            return self.toast(app, "Claude đang làm việc, hãy chờ hoặc bấm Dừng.", true);
        }
        self.refresh_marks(app);
        let open: Vec<Mark> = self.current_marks().into_iter().filter(|m| m.status == "open").collect();
        if open.is_empty() {
            return;
        }
        let prompt = marks::marks_prompt(sel.root, &sel.rel, &open, &self.scenes);
        let summary: Vec<String> = open.iter().map(|m| format!("• {} {}", marks::fmt_time(m.t), m.note.trim())).collect();
        let shown = format!("Gửi {} đánh dấu trên {}:\n{}", open.len(), sel.rel, summary.join("\n"));
        self.side.auto_fixed = false;
        if self.send(app, prompt, shown) {
            for m in &open {
                let saved = marks::update(&self.project, &m.id, "status", "sent");
                self.report(app, saved);
            }
            self.refresh_marks(app);
        }
    }

    // ---------- Claude ----------
    fn chat_add(&mut self, kind: &str, text: impl Into<SharedString>, meta: impl Into<SharedString>) {
        if self.side.chat.row_count() >= CHAT_LIMIT {
            self.side.chat.remove(0);
        }
        self.side.chat.push(ChatItem { kind: kind.into(), text: text.into(), meta: meta.into() });
    }

    /// Gửi một yêu cầu cho Claude. false = chưa gửi được (đang bận hoặc dự án thiếu CLAUDE.md).
    pub fn send(&mut self, app: &App, prompt: String, shown: String) -> bool {
        if self.side.run.is_some() {
            self.toast(app, "Claude đang làm việc, hãy chờ hoặc bấm Dừng.", true);
            return false;
        }
        if self.tools.job.as_ref().is_some_and(|(_, template)| *template) {
            self.toast(app, "Đang render bản sửa chữ, chờ xong rồi mới nhờ Claude (tránh hai bên ghi cùng một file).", true);
            return false;
        }
        let side = app.global::<Side>();
        side.set_tab("chat".into());
        if let Err(x) = self.ready.clone() {
            self.chat_add("err", format!("{x} Chưa gửi gì cho Claude; bấm \"Đổi dự án\" để chọn thư mục khác."), "");
            return false;
        }
        let (voice, ratio) = (self.side.settings.voice.clone(), self.side.settings.ratio.clone());
        let voice_meta = if voice == "auto" { String::new() } else { format!("Giọng đọc: {voice} · ") };
        self.chat_add("user", shown, if ratio.is_empty() { voice_meta } else { format!("{voice_meta}Khung hình: {ratio}") });
        self.side.exports_before = self.exports.iter().map(|x| x.name.clone()).collect();
        // VS_CLAUDE: lệnh thay thế khi tự kiểm tra, chỉ nhận khi đang chạy trên dự án tạm
        let program = std::env::var("VS_PROJECT").ok().and_then(|_| std::env::var("VS_CLAUDE").ok()).unwrap_or_else(|| "claude".into());
        // phim của Studio là dữ liệu do app tự vẽ và tự đọc: không gắn yêu cầu giọng/khung của việc dựng Remotion
        let studio = prompt.starts_with(crate::studio_media::STUDIO_PROMPT_START);
        let full = if studio { prompt } else { prompt + &marks::voice_line(&voice) + &marks::ratio_line(&ratio) };
        self.side.run = Some(claude::start(self.project.clone(), program, full, self.side.settings.session.clone()));
        side.set_busy(true);
        true
    }

    /// Yêu cầu do người dùng bấm (kịch bản, học từ clip): cho phép tự sửa thiếu tiếng lại từ đầu.
    pub fn ask_claude(&mut self, app: &App, prompt: String, shown: String) -> bool {
        self.side.auto_fixed = false;
        self.send(app, prompt, shown)
    }

    pub fn send_box(&mut self, app: &App) {
        let side = app.global::<Side>();
        let typed = side.get_prompt().trim().to_string();
        if typed.is_empty() || self.side.run.is_some() {
            return; // đang bận thì giữ nguyên chữ trong ô
        }
        let watching = self.selected.as_ref().map_or(String::new(), |s| {
            let at = self.engine.as_ref().map_or(String::new(), |e| format!(" ở giây {:.1}", e.shown));
            format!("\n\n(Tôi đang xem: {}/{}{at})", s.root, s.rel)
        });
        self.side.auto_fixed = false;
        if self.send(app, typed.clone() + &watching, typed) {
            side.set_prompt("".into());
        }
    }

    pub fn ask_scenes(&mut self, app: &App) {
        let Some(sel) = self.selected.clone() else { return };
        self.side.auto_fixed = false;
        self.send(app, marks::scenes_prompt(sel.root, &sel.rel), format!("Lập danh sách cảnh cho {}", sel.rel));
    }

    pub fn stop_claude(&self) {
        if let Some(run) = &self.side.run {
            run.stop();
        }
    }

    pub fn new_chat(&mut self, app: &App) {
        if self.side.run.is_some() {
            return;
        }
        self.side.settings.session.clear();
        self.save_settings(app);
        self.side.chat.set_vec(Vec::new());
        self.toast(app, "Đã bắt đầu cuộc trò chuyện mới", false);
    }

    /// Đóng app giữa lúc Claude chạy: dừng nó và chờ khôi phục xong video cũ.
    pub fn quit_claude(&mut self) {
        if let Some(run) = self.side.run.take() {
            run.stop_and_wait();
        }
    }

    pub fn tick_side(&mut self, app: &App) {
        if let Some(p) = self.side.preview.as_mut() {
            if p.tick().is_err() || !p.playing {
                self.side.preview = None;
            }
        }
        let events: Vec<claude::Event> = self.side.run.as_ref().map(|r| r.events.try_iter().collect()).unwrap_or_default();
        for event in events {
            match event {
                claude::Event::Line(line) => {
                    let (session, parts) = claude::parse_line(&line);
                    if let Some(s) = session.filter(|s| *s != self.side.settings.session) {
                        self.side.settings.session = s;
                        self.save_settings(app);
                    }
                    for part in parts {
                        match part {
                            claude::Part::Text(t) => self.chat_add("bot", t, ""),
                            claude::Part::Tool(t) => self.chat_add("tool", t, ""),
                            claude::Part::Error(t) => self.chat_add("err", t, ""),
                        }
                    }
                }
                claude::Event::Protected(kept) => {
                    let mut saved = Vec::new();
                    for k in kept {
                        match k {
                            claude::Kept::Version(old, new) => saved.push(format!("{old} giữ nguyên, bản mới lưu thành {new}")),
                            claude::Kept::Restored(name) => saved.push(format!("{name} bị xoá nên mình đã khôi phục")),
                            claude::Kept::Failed(name, backup) => {
                                let hint = backup.map_or("không có bản sao lưu".to_string(), |p| format!("bản gốc còn ở {}", p.display()));
                                self.chat_add("err", format!("CHÚ Ý: {name} đã bị thay đổi và app không khôi phục được; {hint}."), "");
                                self.toast(app, format!("Không khôi phục được {name}. Xem tab Claude."), true);
                            }
                        }
                    }
                    if !saved.is_empty() {
                        self.chat_add("bot", format!("Mình đã chặn việc ghi đè video cũ:
{}", saved.join("
")), "");
                    }
                }
                claude::Event::Done { code, errors } => self.claude_done(app, code, errors),
            }
        }
    }

    fn claude_done(&mut self, app: &App, code: i32, errors: String) {
        self.side.run = None;
        app.global::<Side>().set_busy(false);
        if code != 0 {
            if errors.contains("No conversation found") {
                self.side.settings.session.clear();
                self.save_settings(app);
                self.chat_add("err", "Cuộc trò chuyện cũ không còn. Mình đã bắt đầu cuộc mới, hãy gửi lại.", "");
            } else if !errors.is_empty() {
                self.chat_add("err", errors, "");
            } else {
                self.chat_add("err", "Claude dừng giữa chừng.", "");
            }
        }
        self.load(app);
        self.load_sounds(app); // Claude có thể vừa ghi danh sách cho video đang xem
        // exports đã xếp mới nhất trước
        let fresh = self.exports.iter().find(|x| !self.side.exports_before.contains(&x.name)).map(|x| (x.rel.clone(), x.path.clone()));
        let Some((rel, path)) = fresh else { return };
        self.side.check_sound = Some(path);
        self.select(app, Some(Selection { root: "exports", rel: rel.clone() }));
        self.render(app);
        // phim Lemo/Remotion nằm ở thư viện video, không phải Studio: chuyển sang để xem ngay
        app.set_mode("video".into());
        self.toast(app, format!("Có bản dựng mới: {rel}"), false);
        let Some(info) = self.engine.as_ref().map(|e| e.info) else { return };
        let (w, h) = info.source;
        let ratio = &self.side.settings.ratio;
        if !ratio.is_empty() && w > 0 && h > 0 && w != h && (w > h) != (ratio == "16:9") {
            let got = if w > h { "16:9 (ngang)" } else { "9:16 (dọc)" };
            let text = format!("Video ra khung {got} nhưng bạn đang chọn {ratio}. Nhờ Claude dựng lại đúng khung nếu cần.");
            self.toast(app, text, true);
        }
        if !info.has_audio {
            self.side.check_sound = None;
            self.fix_silent(app, &rel, "không có track âm thanh");
        }
    }

    /// Video bắt buộc có tiếng: bản mới bị câm thì tự nhờ làm lại, tối đa một lần liền.
    fn fix_silent(&mut self, app: &App, rel: &str, why: &str) {
        if self.side.auto_fixed {
            return;
        }
        self.side.auto_fixed = true;
        self.chat_add("err", format!("Video {rel} {why}. Đang yêu cầu Claude thêm tiếng."), "");
        self.send(app, marks::silent_prompt(rel, why), "Video chưa có tiếng, yêu cầu Claude thêm tiếng (tự động).".into());
    }

    pub fn got_loudness(&mut self, app: &App, path: PathBuf, db: Option<f64>) {
        let current = self.selected.as_ref().is_some_and(|s| self.project.join(s.root).join(&s.rel) == path);
        if current {
            let label = match db {
                Some(d) if d > SILENT_DB => format!("có tiếng ({d:.0} dB)"),
                Some(_) => "KHÔNG có tiếng".into(),
                None => "không đo được âm lượng".into(),
            };
            app.set_now_sub(format!("{} · {label}", self.sub_base).into());
        }
        if self.side.check_sound.as_ref() == Some(&path) {
            self.side.check_sound = None;
            if let Some(d) = db.filter(|d| *d <= SILENT_DB) {
                let rel = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.fix_silent(app, &rel, &format!("âm thanh gần như im lặng ({d:.0} dB)"));
            }
        }
    }

    /// Đang chạy Claude thì không cho xoá/đổi tên video đã dựng: bước bảo vệ sẽ khôi phục lại chúng.
    pub(crate) fn exports_locked(&mut self, app: &App, pending: &Pending) -> bool {
        let locked = self.side.run.is_some() && matches!(pending, Pending::Delete("exports", _) | Pending::Rename("exports", _));
        if locked {
            self.toast(app, "Claude đang làm việc: chờ xong rồi mới xoá bản đã dựng.", true);
        }
        locked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cai_dat_sai_thi_ve_mac_dinh_va_doc_am_luong() {
        let s = parse_settings("{hong");
        assert_eq!((s.session.as_str(), s.voice.as_str(), s.ratio.as_str()), ("", "Ngọc Linh", ""));
        let s = parse_settings(r#"{"session":"abc","voice":"auto","ratio":"16:9"}"#);
        assert_eq!((s.session.as_str(), s.voice.as_str(), s.ratio.as_str()), ("abc", "auto", "16:9"));
        assert_eq!(parse_settings(r#"{"voice":"Lạ"}"#).voice, "Ngọc Linh");
        assert_eq!(parse_loudness("x\n[Parsed_volumedetect_0 @ 0] mean_volume: -18.4 dB\nmax_volume: -1.0 dB"), Some(-18.4));
        assert_eq!(parse_loudness("mean_volume: -inf dB"), Some(f64::NEG_INFINITY));
        assert_eq!(parse_loudness("không có gì"), None);
    }
}
