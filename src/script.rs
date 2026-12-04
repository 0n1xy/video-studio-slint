// Kịch bản tự kiểm tra: gọi đúng các callback mà nút bấm gọi, ghi trạng thái ra script.log và chụp cửa sổ của app.
// Chỉ chạy khi đặt VS_SCRIPT; luôn chạy trên dự án tạm (VS_PROJECT). VS_SCRIPT_SOURCE = thư mục file để thử nhập.
use crate::{App, Scripts, Selection, Side, State, Studio, Tools};
use slint::{ComponentHandle, Model};
use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Ctx {
    app: App,
    state: Rc<RefCell<State>>,
    out: PathBuf,
    log: std::fs::File,
    mark: f32,
}

impl Ctx {
    fn say(&mut self, text: String) {
        let _ = writeln!(self.log, "{text}");
    }
    fn check(&mut self, name: &str, ok: bool, detail: String) {
        self.say(format!("{} {name}: {detail}", if ok { "DAT " } else { "HONG" }));
    }
    fn side(&self) -> Side<'_> {
        self.app.global::<Side>()
    }
    fn chat(&self) -> String {
        self.side().get_chat().iter().map(|m| format!("[{}] {}\n", m.kind, m.text)).collect()
    }
    fn project(&self) -> PathBuf {
        PathBuf::from(std::env::var_os("VS_PROJECT").unwrap_or_default())
    }
    fn file(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.project().join(rel)).unwrap_or_default()
    }
    /// lời gọi claude giả gần nhất: (số lần đã gọi, tham số, lời nhắc)
    fn last_call(&self) -> (usize, Vec<String>, String) {
        let dir = self.project().join(".studio/fake");
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        files.sort();
        let v: serde_json::Value = files.last().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let argv = v["argv"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect();
        (files.len(), argv, v["prompt"].as_str().unwrap_or("").to_string())
    }
    // sự kiện chuột/phím đi qua đúng đường như người dùng bấm (hit-test, tiêu điểm, phím tắt)
    fn click(&self, x: f32, y: f32) {
        use slint::platform::{PointerEventButton, WindowEvent as W};
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        self.app.window().dispatch_event(W::PointerMoved { position });
        self.app.window().dispatch_event(W::PointerPressed { position, button });
        self.app.window().dispatch_event(W::PointerReleased { position, button });
    }
    fn key(&self, text: impl Into<slint::SharedString>, down: bool) {
        use slint::platform::WindowEvent as W;
        let text = text.into();
        self.app.window().dispatch_event(if down { W::KeyPressed { text } } else { W::KeyReleased { text } });
    }
    fn press(&self, text: impl Into<slint::SharedString>) {
        let text = text.into();
        self.key(text.clone(), true);
        self.key(text, false);
    }
    fn drag(&self, from: (f32, f32), to: (f32, f32)) {
        use slint::platform::{PointerEventButton, WindowEvent as W};
        let at = |p: (f32, f32)| slint::LogicalPosition::new(p.0, p.1);
        let button = PointerEventButton::Left;
        self.app.window().dispatch_event(W::PointerMoved { position: at(from) });
        self.app.window().dispatch_event(W::PointerPressed { position: at(from), button });
        for k in 1..=4 {
            let f = k as f32 / 4.0;
            self.app.window().dispatch_event(W::PointerMoved { position: at((from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f)) });
        }
        self.app.window().dispatch_event(W::PointerReleased { position: at(to), button });
    }
    fn say_to_claude(&self, text: &str) {
        self.side().set_prompt(text.into());
        self.side().invoke_send();
    }
    fn rows(&self) -> Vec<String> {
        self.app.get_rows().iter().map(|r| r.rel.to_string()).collect()
    }
    fn shot(&mut self, name: &str) {
        match self.app.window().take_snapshot() {
            Ok(buffer) => {
                let path = self.out.join(format!("{name}-{}x{}.rgba", buffer.width(), buffer.height()));
                let _ = std::fs::write(path, buffer.as_bytes());
            }
            Err(x) => self.say(format!("khong chup duoc {name}: {x}")),
        }
    }
}

type Step = (u64, Box<dyn Fn(&mut Ctx)>);

fn steps(source: &Path) -> Vec<Step> {
    let mut list: Vec<Step> = Vec::new();
    if std::env::var("VS_SCRIPT_ONLY").is_ok_and(|v| v == "nho") {
        list.push((4000, Box::new(|c: &mut Ctx| {
            small_window(c);
            c.app.invoke_card_clicked("scared.mp4".into());
        })));
        list.push((1500, Box::new(|c: &mut Ctx| c.app.global::<Tools>().invoke_toggle_cut())));
        list.push((900, Box::new(|c: &mut Ctx| {
            let size = c.app.window().size();
            c.say(format!("co cua so: {}x{} (ti le {})", size.width, size.height, c.app.window().scale_factor()));
            c.shot("26-nho-cat");
        })));
        return list;
    }
    if std::env::var("VS_SCRIPT_ONLY").is_ok_and(|v| v == "flow") {
        flow_steps(&mut list);
        return list;
    }
    if std::env::var("VS_SCRIPT_ONLY").is_ok_and(|v| v == "studio") {
        studio_steps(&mut list);
        return list;
    }
    if std::env::var("VS_SCRIPT_ONLY").is_ok_and(|v| v == "4") {
        phase4(&mut list);
        return list;
    }
    if std::env::var("VS_SCRIPT_ONLY").is_ok_and(|v| v == "3") {
        phase3(&mut list);
        return list;
    }
    macro_rules! step {
        ($wait:expr, |$c:ident| $body:block) => {
            list.push(($wait, Box::new(move |$c: &mut Ctx| $body)))
        };
    }
    step!(5000, |c| {
        let (rows, cards) = (c.rows(), c.app.get_cards().row_count());
        c.check("mo app", rows == ["bo", "anh.webp", "hong.mp4", "nhac.mp3"] && cards == 3, format!("dong={rows:?} the={cards} ({})", c.app.get_export_count()));
        let thumbs = c.app.get_cards().iter().filter(|k| k.thumb.size().width > 0).count();
        c.check("anh thu nho", thumbs == 2 || thumbs == 3, format!("{thumbs}/3 the co anh (1 video hong khong co)"));
        c.shot("01-mo-app");
    });
    step!(300, |c| {
        c.app.invoke_row_clicked("bo".into());
        let rows = c.rows();
        c.check("mo thu muc", rows.contains(&"bo/trong.png".to_string()), format!("{rows:?}"));
        c.app.invoke_search_changed("NHAC".into());
        let found = c.rows();
        c.app.invoke_search_changed("".into());
        c.app.invoke_kind_picked("audio".into());
        let audio = c.rows();
        c.app.invoke_kind_picked("all".into());
        c.check("tim va loc", found == ["nhac.mp3"] && audio == ["nhac.mp3"], format!("{found:?} {audio:?}"));
    });
    step!(300, |c| {
        let began = Instant::now();
        c.app.invoke_card_clicked("scared-v2.mp4".into());
        let took = began.elapsed().as_millis();
        let (view, sub, scenes) = (c.app.get_view().to_string(), c.app.get_now_sub().to_string(), c.app.get_scenes().row_count());
        c.check("chon ban da dung", view == "video" && scenes == 6, format!("view={view} canh={scenes} mo mat {took} ms | {sub}"));
    });
    step!(1500, |c| {
        c.app.invoke_toggle();
    });
    step!(2500, |c| {
        let (p, playing) = (c.app.get_position(), c.app.get_playing());
        c.check("phat", playing && p > 1.8 && p < 3.2, format!("sau 2.5s o {p:.2}s, canh {}: {}", c.app.get_scene_index(), c.app.get_scene_text()));
        c.shot("02-dang-phat");
        c.app.invoke_toggle();
    });
    step!(300, |c| {
        c.app.invoke_seek(12.0);
    });
    step!(900, |c| {
        let p = c.app.get_position();
        c.check("tua", (p - 12.0).abs() < 0.05, format!("{p:.3}"));
        c.mark = p;
        c.app.invoke_step(1);
    });
    step!(500, |c| {
        let d = c.app.get_position() - c.mark;
        c.check("toi 1 khung", (d - 1.0 / 30.0).abs() < 0.01, format!("{d:.4}s"));
        c.mark = c.app.get_position();
        c.app.invoke_nudge(-1.0);
    });
    step!(900, |c| {
        let d = c.mark - c.app.get_position();
        c.check("lui 1 giay", (d - 1.0).abs() < 0.05, format!("{d:.3}s"));
        c.app.invoke_scene_clicked(3);
    });
    step!(900, |c| {
        let start = c.state.borrow().scenes[3].start as f32;
        let (p, i) = (c.app.get_position(), c.app.get_scene_index());
        c.check("bam canh", (p - start).abs() < 0.06 && i == 3, format!("o {p:.2}s (canh bat dau {start:.2}), chi so {i}"));
        c.app.invoke_speed("2×".into());
    });
    step!(900, |c| {
        c.mark = c.app.get_position();
        c.app.invoke_toggle();
    });
    step!(2000, |c| {
        let d = c.app.get_position() - c.mark;
        c.check("toc do 2x", d > 3.2 && d < 4.4, format!("2s that di {d:.2}s"));
        c.app.invoke_toggle();
        c.app.invoke_speed("1×".into());
        c.app.invoke_row_clicked("nhac.mp3".into());
    });
    step!(800, |c| {
        c.app.invoke_toggle();
    });
    step!(1500, |c| {
        let (view, p) = (c.app.get_view().to_string(), c.app.get_position());
        c.check("am thanh", view == "audio" && p > 0.9 && p < 2.0, format!("view={view} o {p:.2}s | {}", c.app.get_now_sub()));
        c.shot("03-am-thanh");
    });
    step!(2500, |c| {
        let (playing, p) = (c.app.get_playing(), c.app.get_position());
        c.check("am thanh dung o cuoi", !playing && p > 2.8, format!("dang phat={playing} o {p:.2}s"));
        c.app.invoke_row_clicked("anh.webp".into());
    });
    step!(900, |c| {
        let (view, size) = (c.app.get_view().to_string(), c.app.get_frame().size());
        c.check("anh webp", view == "image" && size.width > 0, format!("{view} {}x{}", size.width, size.height));
        c.app.invoke_row_clicked("hong.mp4".into());
    });
    step!(900, |c| {
        let view = c.app.get_view().to_string();
        c.check("file hong", view == "error", format!("{view}: {}", c.app.get_view_message()));
        c.shot("04-file-hong");
        c.app.invoke_row_clicked("bo".into()); // đóng và chọn thư mục "bo"
        c.app.invoke_new_folder();
    });
    step!(400, |c| {
        c.shot("05-hop-thoai");
        c.app.invoke_dialog_done(true, "moi".into());
        let ok = c.state.borrow().lib.iter().any(|x| x.rel == "bo/moi" && x.is_dir);
        c.check("thu muc moi", ok, "bo/moi".into());
        c.app.invoke_row_action("rename".into(), "anh.webp".into());
        c.app.invoke_dialog_done(true, "ten-moi.webp".into());
        c.app.invoke_row_action("move".into(), "ten-moi.webp".into());
    });
    step!(400, |c| {
        c.shot("06-chuyen");
        c.app.invoke_dialog_done(true, "bo".into());
        let ok = c.state.borrow().lib.iter().any(|x| x.rel == "bo/ten-moi.webp");
        c.check("doi ten roi chuyen", ok, "bo/ten-moi.webp".into());
        c.app.invoke_row_action("delete".into(), "hong.mp4".into());
        c.app.invoke_dialog_done(false, "".into());
        let kept = c.state.borrow().lib.iter().any(|x| x.rel == "hong.mp4");
        c.check("huy xoa", kept, "file con nguyen".into());
        c.app.invoke_card_clicked("scared.mp4".into());
        let chosen = matches!(&c.state.borrow().selected, Some(Selection { root: "exports", rel }) if rel == "scared.mp4");
        let on: Vec<String> = c.app.get_cards().iter().flat_map(|k| k.versions.iter().filter(|v| v.on).map(|v| v.label.to_string()).collect::<Vec<_>>()).collect();
        c.check("chon phien ban v1", chosen && on == ["v1"], format!("{on:?}"));
    });
    let source = source.to_path_buf();
    step!(300, |c| {
        // như khi thả nhiều file vào cửa sổ: dồn vào hàng đợi rồi để vòng lặp nhập
        let mut st = c.state.borrow_mut();
        st.dropped = vec![source.join("tha-1.png"), source.join("tha-thu-muc")];
        st.dropped_at = Instant::now();
    });
    step!(1500, |c| {
        let st = c.state.borrow();
        let ok = ["bo/tha-1.png", "bo/tha-thu-muc/ben-trong.txt"].iter().all(|r| st.lib.iter().any(|x| &x.rel == r));
        drop(st);
        c.check("nhap file tha vao", ok, c.app.get_toast().to_string());
        c.shot("07-sau-nhap");
    });
    phase2(&mut list);
    list
}

pub fn start(app: &App, state: Rc<RefCell<State>>, out: PathBuf) -> slint::Timer {
    let source = PathBuf::from(std::env::var_os("VS_SCRIPT_SOURCE").unwrap_or_default());
    assert!(std::env::var_os("VS_PROJECT").is_some(), "kịch bản chỉ được chạy trên dự án tạm (VS_PROJECT)");
    let _ = std::fs::create_dir_all(&out);
    let log = std::fs::File::create(out.join("script.log")).expect("tạo script.log");
    let mut ctx = Ctx { app: app.clone_strong(), state, out, log, mark: 0.0 };
    let list = steps(&source);
    let (mut next, mut since) = (0, Instant::now());
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(50), move || {
        let Some((wait, action)) = list.get(next) else {
            ctx.say("XONG".into());
            let _ = slint::quit_event_loop();
            return;
        };
        if since.elapsed() >= Duration::from_millis(*wait) {
            action(&mut ctx);
            next += 1;
            since = Instant::now();
        }
    });
    timer
}

fn phase2(list: &mut Vec<Step>) {
    macro_rules! step {
        ($wait:expr, |$c:ident| $body:block) => {
            list.push(($wait, Box::new(move |$c: &mut Ctx| $body)))
        };
    }
    step!(300, |c| {
        c.app.invoke_card_clicked("scared.mp4".into());
        c.app.invoke_seek(5.0);
    });
    step!(1500, |c| {
        let sub = c.app.get_now_sub().to_string();
        c.check("do am luong", sub.contains("dB)") || sub.contains("KHÔNG có tiếng"), sub);
        c.side().invoke_add_mark();
        c.app.invoke_seek(12.0);
    });
    step!(900, |c| {
        c.side().invoke_add_mark();
        let rows: Vec<_> = c.side().get_marks().iter().collect();
        let ok = rows.len() == 2 && rows.iter().all(|m| m.has_frame && m.status == "open") && c.side().get_ticks().row_count() == 2 && c.side().get_open_count() == 2;
        c.check("them 2 danh dau", ok, rows.iter().map(|m| format!("{} {} canh={}; ", m.time, m.status_label, m.scene)).collect());
        if let [a, b] = rows.as_slice() {
            c.side().invoke_mark_note(a.id.clone(), "chữ che mặt".into());
            c.side().invoke_mark_done(b.id.clone());
        }
        let saved = String::from_utf8_lossy(&c.file("marks.json")).to_string();
        c.check("ghi chu va xong", c.side().get_open_count() == 1 && saved.contains("chữ che mặt") && saved.contains("\"done\""), format!("con {} mo", c.side().get_open_count()));
    });
    step!(600, |c| {
        c.shot("08-danh-dau");
        c.side().invoke_play_voice("Ngọc Linh".into());
        c.check("nghe thu giong co san", !c.app.get_toast_bad(), c.app.get_toast().to_string());
    });
    step!(1500, |c| {
        c.side().invoke_play_voice("Trúc Ly".into()); // dự án thử không có tts.py
    });
    step!(4000, |c| {
        let toast = c.app.get_toast().to_string();
        c.check("giong chua co mau thi bao loi", toast.contains("Không tạo được mẫu") && c.side().get_voice_loading().is_empty(), toast);
        c.side().invoke_pick_ratio("16:9".into());
        c.side().set_voices_open(true);
    });
    step!(600, |c| {
        c.shot("09-chon-giong");
        c.app.invoke_card_clicked("scared.mp4".into());
        c.side().invoke_pick_voice("Ngọc Huyền".into()); // đang xem bản đã dựng: tự nhờ dựng lại
    });
    step!(3000, |c| {
        let (n, argv, prompt) = c.last_call();
        let ok = n == 1 && prompt.contains("Đổi giọng đọc của video exports/scared.mp4") && prompt.contains("--voice \"Ngọc Huyền\"") && prompt.contains("width=1920, height=1080");
        c.check("doi giong thi gui claude", ok && !c.side().get_busy() && c.chat().contains("[bot] Xong."), format!("lan {n}, {} ky tu", prompt.len()));
        let allowed = argv.iter().position(|a| a == "--allowedTools").and_then(|i| argv.get(i + 1)).cloned().unwrap_or_default();
        c.check("tham so claude nguyen ven", argv.first().is_some_and(|a| a == "-p") && allowed.starts_with("Read,Edit,Write") && allowed.contains("Bash(ffmpeg:*)") && allowed.ends_with("WebFetch") && !argv.contains(&"--resume".to_string()), format!("{argv:?}"));
        c.side().invoke_pick_ratio("9:16".into());
        c.app.invoke_card_clicked("scared.mp4".into());
    });
    step!(900, |c| {
        let _ = std::fs::copy(c.project().join("exports/scared.mp4"), c.out.join("scared.goc"));
        c.side().invoke_send_marks();
        let (tab, busy) = (c.side().get_tab().to_string(), c.side().get_busy());
        c.check("gui danh dau", tab == "chat" && busy && c.side().get_open_count() == 0, format!("tab={tab} busy={busy}"));
    });
    step!(7000, |c| {
        let chat = c.chat();
        let restored = std::fs::read(c.out.join("scared.goc")).is_ok_and(|b| !b.is_empty() && b == c.file("exports/scared.mp4"));
        let kept = c.file("exports/scared-v3.mp4") == c.file("exports/rau.mp4");
        c.check("chan ghi de", restored && kept && chat.contains("chặn việc ghi đè"), format!("goc={restored} ban moi={kept}"));
        let title = c.app.get_now_title().to_string();
        c.check("chon ban moi", title == "moi.mp4", title);
        let (n, argv, prompt) = c.last_call();
        let resumed = argv.windows(2).any(|w| w[0] == "--resume" && w[1] == "phien-gia");
        c.check("video cam thi tu nho them tieng 1 lan", n == 3 && prompt.contains("mọi video phải có tiếng") && prompt.contains("âm thanh gần như im lặng") && resumed && !c.side().get_busy(), format!("so lan goi={n} resume={resumed}"));
        c.check("chat co cong cu, bo markdown", chat.contains("[tool] Bash · npx remotion render") && chat.contains("[bot] Mình đã xem ảnh khung hình"), chat.replace('\n', " | ").chars().take(900).collect());
        c.shot("10-chat");
        c.say_to_claude("xin chào");
    });
    step!(2500, |c| {
        let (n, _, prompt) = c.last_call();
        let ok = n == 4 && prompt.starts_with("xin chào\n\n(Tôi đang xem: exports/moi.mp4 ở giây") && prompt.contains("(dọc, 1080×1920)") && c.side().get_prompt().is_empty();
        c.check("go o chat", ok, prompt.chars().take(80).collect());
        c.say_to_claude("LOI phien");
    });
    step!(2500, |c| {
        let settings = String::from_utf8_lossy(&c.file(".studio/slint.json")).to_string();
        c.check("phien cu mat", c.chat().contains("Cuộc trò chuyện cũ không còn") && settings.contains("\"session\":\"\""), settings);
        c.say_to_claude("NGU lan 1");
    });
    step!(2500, |c| {
        c.check("dang chay thi xoa mat file cu", c.side().get_busy() && !c.project().join("exports/rau.mp4").exists(), "rau.mp4 da bi claude gia xoa".into());
        c.app.invoke_card_delete("scared.mp4".into());
        c.app.invoke_dialog_done(true, "".into());
        let there = c.project().join("exports/scared.mp4").is_file();
        c.check("khoa xoa khi dang chay", there && c.app.get_toast().contains("Claude đang làm việc"), c.app.get_toast().to_string());
        c.say_to_claude("cau thu hai");
        c.check("dang ban thi giu chu", c.side().get_prompt() == "cau thu hai", c.side().get_prompt().to_string());
        c.shot("11-dang-chay");
        c.side().invoke_stop();
    });
    step!(3000, |c| {
        c.check("dung va khoi phuc", !c.side().get_busy() && c.project().join("exports/rau.mp4").is_file(), format!("busy={}", c.side().get_busy()));
    });
    step!(500, |c| {
        let size = c.app.window().size().to_logical(c.app.window().scale_factor());
        c.side().set_prompt("".into());
        c.click(size.width - 180.0, size.height - 95.0); // ô chat
        let marks = c.side().get_marks().row_count();
        for k in ["m", " ", "a"] {
            c.press(k);
        }
        c.key(slint::platform::Key::Shift, true);
        c.press(slint::platform::Key::Return);
        c.key(slint::platform::Key::Shift, false);
        c.press("b");
        let typed = c.side().get_prompt().to_string();
        let quiet = c.side().get_marks().row_count() == marks && !c.app.get_playing() && !c.side().get_busy();
        c.check("go phim trong o chat", typed == "m a
b" && quiet, format!("{typed:?} khong kich phim tat={quiet}"));
        c.press(slint::platform::Key::Return);
        c.check("Enter gui", c.side().get_busy() && c.side().get_prompt().is_empty(), format!("busy={} con lai={:?}", c.side().get_busy(), c.side().get_prompt()));
    });
    step!(2500, |c| {
        let (_, _, prompt) = c.last_call();
        c.check("loi nhac go tay", prompt.starts_with("m a
b

(Tôi đang xem:"), prompt.chars().take(30).collect());
        c.click(360.0, 300.0); // bấm khung hình: trả phím tắt về cửa sổ
    });
    step!(500, |c| {
        c.click(c.app.window().size().to_logical(c.app.window().scale_factor()).width / 2.0, 300.0);
    });
    step!(500, |c| {
        let before = c.side().get_marks().row_count();
        c.press("m");
        let after = c.side().get_marks().row_count();
        c.check("phim M danh dau", after == before + 1, format!("{before} -> {after}"));
        c.say_to_claude("NGU lan 2");
    });
    step!(2500, |c| {
        c.app.window().dispatch_event(slint::platform::WindowEvent::CloseRequested);
    });
    step!(700, |c| {
        let (dialog, title) = (c.app.get_dialog().to_string(), c.app.get_dialog_title().to_string());
        c.check("dong app thi hoi truoc", dialog == "confirm" && c.app.window().is_visible(), title);
        c.shot("12-hoi-dong");
        c.say("XONG (bam Dung va dong)".into());
        c.app.invoke_dialog_done(true, "".into());
    });
}

/// Thu cửa sổ về cỡ nhỏ nhất qua winit (set_size của Slint không đổi được cửa sổ đang mở).
fn small_window(c: &Ctx) {
    use slint::winit_030::{WinitWindowAccessor, winit};
    c.app.window().with_winit_window(|w| {
        w.set_maximized(false);
        let _ = w.request_inner_size(winit::dpi::LogicalSize::new(1180.0, 680.0));
    });
}

fn phase3(list: &mut Vec<Step>) {
    macro_rules! step {
        ($wait:expr, |$c:ident| $body:block) => {
            list.push(($wait, Box::new(move |$c: &mut Ctx| $body)))
        };
    }
    fn tools(c: &Ctx) -> Tools<'_> {
        c.app.global::<Tools>()
    }
    fn blocks(c: &Ctx) -> Vec<(String, f32)> {
        tools(c).get_cut_blocks().iter().map(|b| (b.label.to_string(), b.len)).collect()
    }
    fn rows(c: &Ctx) -> Vec<(String, String, String)> {
        tools(c).get_rows().iter().map(|r| (r.kind.to_string(), r.label.to_string(), r.value.to_string())).collect()
    }
    fn stt_link(c: &Ctx) -> PathBuf {
        c.project().join(".studio/stt")
    }

    // ----- Cắt -----
    step!(5000, |c| {
        c.app.invoke_card_clicked("lang.mp4".into());
    });
    step!(1200, |c| {
        tools(c).invoke_toggle_cut();
        c.check("mo thanh cat", tools(c).get_cut_open() && blocks(c).len() == 1 && !tools(c).get_can_export(), tools(c).get_cut_info().to_string());
        c.app.invoke_seek(4.0);
    });
    step!(900, |c| {
        tools(c).invoke_cut_split();
        let two = blocks(c);
        c.check("tach", two.len() == 2 && tools(c).get_can_export() && (two[0].1 - 4.0 / 6.0).abs() < 0.02, format!("{two:?}"));
        tools(c).invoke_cut_shift(-1);
        let swapped = blocks(c);
        c.check("doi cho", swapped.len() == 2 && (swapped[0].1 - 2.0 / 6.0).abs() < 0.02, format!("{swapped:?}"));
        tools(c).invoke_cut_undo();
        tools(c).invoke_cut_undo();
        c.check("hoan tac 2 lan", blocks(c).len() == 1 && !tools(c).get_can_undo(), tools(c).get_cut_info().to_string());
    });
    step!(600, |c| {
        tools(c).invoke_cut_silence(1, 0);
        c.check("dang do lang", tools(c).get_job().contains("dò khoảng lặng"), tools(c).get_job().to_string());
    });
    step!(2500, |c| {
        let b = blocks(c);
        c.check("cat khoang lang", b.len() == 2 && tools(c).get_job().is_empty(), format!("{} | {}", tools(c).get_cut_info(), c.app.get_toast()));
        tools(c).invoke_cut_play();
    });
    step!(1000, |c| {
        let head = tools(c).get_cut_head();
        c.check("xem tu dau", c.app.get_playing() && head > 0.05 && head < 0.4, format!("dau phat {head:.3}"));
        c.shot("21-cat");
    });
    step!(6000, |c| {
        let p = c.app.get_position();
        c.check("phat het cac doan roi dung", !c.app.get_playing() && p > 5.7, format!("o {p:.2}s"));
        // bấm vào thanh cắt: 75% theo timeline đã bỏ đoạn lặng
        tools(c).invoke_cut_click(0.75);
    });
    step!(900, |c| {
        let (p, head) = (c.app.get_position(), tools(c).get_cut_head());
        c.check("bam tren thanh cat", (head - 0.75).abs() < 0.02 && p > 4.4, format!("video {p:.2}s, timeline {head:.3}"));
        c.app.invoke_toggle(); // phát từ giữa đoạn trong chế độ cắt
    });
    step!(700, |c| {
        c.check("phat tu vi tri dang dung", c.app.get_playing() && c.app.get_position() > 4.6, format!("{:.2}s", c.app.get_position()));
        c.app.invoke_toggle();
        c.click(c.app.window().size().to_logical(c.app.window().scale_factor()).width / 2.0, 200.0);
        c.app.invoke_toggle();
        tools(c).invoke_cut_click(0.25);
    });
    step!(900, |c| {
        let before = blocks(c).len();
        c.press("s");
        let split = blocks(c).len();
        c.press(slint::platform::Key::Delete);
        let deleted = blocks(c).len();
        c.key(slint::platform::Key::Control, true);
        c.press("z");
        c.key(slint::platform::Key::Control, false);
        let undone = blocks(c).len();
        c.check("phim S, Delete, Ctrl+Z", split == before + 1 && deleted == before && undone == before + 1, format!("{before} -> {split} -> {deleted} -> {undone}"));
        c.press(slint::platform::Key::Control); // không làm gì
        tools(c).invoke_cut_undo();
        let _ = std::fs::copy(c.project().join("exports/lang.mp4"), c.out.join("lang.goc"));
        tools(c).invoke_cut_export();
    });
    step!(5000, |c| {
        let title = c.app.get_now_title().to_string();
        let same = std::fs::read(c.out.join("lang.goc")).is_ok_and(|b| b == c.file("exports/lang.mp4"));
        let seconds = c.app.get_duration();
        c.check("xuat ban cat", title == "lang-cat.mp4" && same && seconds > 4.6 && seconds < 5.5 && !tools(c).get_cut_open(), format!("{title} {seconds:.2}s goc giu nguyen={same}"));
        c.app.invoke_card_clicked("lang.mp4".into());
    });
    step!(1200, |c| {
        tools(c).invoke_toggle_cut();
        c.check("ban cat do dang van con", blocks(c).len() == 2, tools(c).get_cut_info().to_string());
        tools(c).invoke_toggle_cut();
    });

    // ----- Ghi chú đánh dấu (lỗi đợt 2) -----
    step!(600, |c| {
        c.side().invoke_add_mark();
        let id = c.side().get_marks().row_data(0).map(|m| m.id).unwrap_or_default();
        c.side().invoke_mark_note(id, "ghi chu moi".into());
        c.side().set_tab("chat".into());
        c.side().set_tab("marks".into());
        let note = c.side().get_marks().row_data(0).map(|m| m.note.to_string()).unwrap_or_default();
        c.check("ghi chu con sau khi doi tab", note == "ghi chu moi", note);
        c.app.invoke_card_clicked("scared.mp4".into());
    });

    // ----- Phụ đề -----
    step!(1500, |c| {
        tools(c).invoke_open_subs();
    });
    step!(1500, |c| {
        let title = c.app.get_dialog_title().to_string();
        c.check("chua cai thi hoi truoc khi tai", c.app.get_dialog() == "confirm" && title.contains("Cài bộ nhận giọng") && c.app.get_dialog_message().contains("720 MB"), title);
        c.app.invoke_dialog_done(false, "".into());
        c.check("khong dong y thi khong lam gi", tools(c).get_job().is_empty() && !stt_link(c).exists(), "khong tai".into());
        // nối tạm bộ nhận giọng đã cài của dự án thật (chỉ đọc), gỡ liên kết ở cuối kịch bản
        let real = std::env::var("VS_STT_REAL").unwrap_or_default();
        let done = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(stt_link(c).as_os_str().to_string_lossy().replace('/', "\\")).arg(real).output().is_ok_and(|o| o.status.success());
        c.check("noi bo nhan giong", done, "junction".into());
        tools(c).invoke_open_subs();
        c.check("dang nhan giong", tools(c).get_job().contains("nhận giọng"), tools(c).get_job().to_string());
    });
    // ghi lại mỗi 5 giây: đang chọn video nào, còn đang chạy không, thông báo gì
    for i in 1..=15 {
        step!(5000, |c| {
            let line = format!("     cho {}s: dang chon={} viec={:?} bang={:?} toast={}", i * 5, c.app.get_now_title(), tools(c).get_job(), tools(c).get_panel(), c.app.get_toast());
            c.say(line);
        });
    }
    step!(100, |c| {
        let r = rows(c);
        c.check("nhan giong ra cac dong", tools(c).get_panel() == "subs" && r.len() > 3, format!("{} dong; {:?} | {}", r.len(), r.iter().take(2).collect::<Vec<_>>(), c.app.get_toast()));
        tools(c).invoke_row_edit(0, "Chữ đã sửa tay".into());
        tools(c).invoke_row_head(1);
    });
    step!(500, |c| {
        c.check("nghe lai mot dong", c.app.get_playing(), format!("{:.2}s", c.app.get_position()));
        c.shot("22-phu-de");
    });
    for _ in 0..8 {
        step!(250, |c| {
            let line = format!("     theo doi: {:.2}s dang phat={} toast={}", c.app.get_position(), c.app.get_playing(), c.app.get_toast());
            c.say(line);
        });
    }
    step!(6000, |c| {
        c.check("het dong thi dung", !c.app.get_playing(), format!("{:.2}s", c.app.get_position()));
        tools(c).invoke_panel_close();
        tools(c).invoke_open_subs();
        let first = rows(c).first().map(|r| r.2.clone()).unwrap_or_default();
        c.check("mo lai giu chu da sua", tools(c).get_panel() == "subs" && tools(c).get_job().is_empty() && first == "Chữ đã sửa tay", first);
        tools(c).invoke_panel_extra();
        let asked = c.app.get_dialog_title().to_string();
        c.app.invoke_dialog_done(false, "".into());
        c.check("nhan lai thi hoi truoc", asked.contains("Nhận lại") && tools(c).get_panel() == "subs", asked);
        tools(c).invoke_panel_ok();
    });
    step!(30000, |c| {
        let srt = String::from_utf8_lossy(&c.file("exports/scared-phude.srt")).to_string();
        let title = c.app.get_now_title().to_string();
        c.check("gan phu de", title == "scared-phude.mp4" && srt.contains("Chữ đã sửa tay"), format!("{title} | {}", c.app.get_toast()));
        c.shot("23-sau-phu-de");
        let _ = std::fs::remove_dir(stt_link(c)); // chỉ gỡ liên kết, không đụng thư mục thật
        c.check("go lien ket", !stt_link(c).exists(), "ok".into());
        c.app.invoke_card_clicked("scared.mp4".into());
    });

    // ----- Sửa chữ -----
    step!(1500, |c| {
        tools(c).invoke_open_edit();
    });
    step!(2000, |c| {
        let r = rows(c);
        c.check("mo bang sua chu", tools(c).get_panel() == "edit" && r.len() == 6 && r[0].0 == "head" && r[4].0 == "image", format!("{r:?}"));
        tools(c).invoke_row_head(2);
    });
    step!(900, |c| {
        let start = c.state.borrow().scenes[1].start as f32;
        c.check("bam ten canh thi tua", (c.app.get_position() - start).abs() < 0.06, format!("{:.2} / {start:.2}", c.app.get_position()));
        tools(c).invoke_panel_ok();
        c.check("chua doi gi thi khong render", tools(c).get_job().is_empty() && c.app.get_toast().contains("Chưa đổi gì"), c.app.get_toast().to_string());
        tools(c).invoke_row_edit(1, "Tiêu đề mới".into());
        tools(c).invoke_panel_close();
        tools(c).invoke_open_edit();
    });
    step!(2000, |c| {
        let kept = rows(c).get(1).map(|r| r.2.clone()).unwrap_or_default();
        c.check("sua do dang van con", kept == "Tiêu đề mới", kept);
        c.shot("24-sua-chu");
        tools(c).invoke_panel_ok();
        c.say_to_claude("trong luc render");
        c.check("dang render thi khong cho nho claude", !c.side().get_busy() && c.side().get_prompt() == "trong luc render" && c.app.get_toast().contains("render"), c.app.get_toast().to_string());
        tools(c).invoke_toggle_cut();
        tools(c).invoke_cut_silence(1, 1);
        c.check("moi luc mot viec", tools(c).get_job().contains("render") && c.app.get_toast().contains("Đang bận"), c.app.get_toast().to_string());
        tools(c).invoke_toggle_cut();
    });
    step!(5000, |c| {
        let title = c.app.get_now_title().to_string();
        let sent = String::from_utf8_lossy(&c.file(".studio/edit-changes.json")).to_string();
        c.check("render ban moi", title == "scared-v9.mp4" && sent == r#"{"tieu-de":"Tiêu đề mới"}"#, format!("{title} {sent}"));
        // cửa sổ nhỏ nhất: thanh cắt vẫn phải vừa
        small_window(c);
        c.app.invoke_card_clicked("scared.mp4".into());
    });
    step!(1500, |c| {
        tools(c).invoke_toggle_cut();
        tools(c).invoke_cut_click(0.4);
    });
    step!(900, |c| {
        tools(c).invoke_cut_split();
    });
    step!(900, |c| {
        c.shot("25-cua-so-nho");
    });
}

fn phase4(list: &mut Vec<Step>) {
    macro_rules! step {
        ($wait:expr, |$c:ident| $body:block) => {
            list.push(($wait, Box::new(move |$c: &mut Ctx| $body)))
        };
    }
    fn lib(c: &Ctx) -> Scripts<'_> {
        c.app.global::<Scripts>()
    }
    fn tools(c: &Ctx) -> Tools<'_> {
        c.app.global::<Tools>()
    }
    fn env_dir(name: &str) -> PathBuf {
        PathBuf::from(std::env::var_os(name).unwrap_or_default())
    }
    fn pick(c: &mut Ctx, dir: PathBuf) {
        let app = c.app.clone_strong();
        c.state.borrow_mut().project_picked(&app, dir);
    }

    step!(5000, |c| {
        let rules = String::from_utf8_lossy(&c.file("CLAUDE.md")).to_string();
        let ok = rules.starts_with("<!-- video-studio:rules") && !c.file(".studio/tts/tts.py").is_empty() && !c.file(".studio/stt/stt.py").is_empty() && !c.file(".claude/skills/yt-script/SKILL.md").is_empty() && !c.file(".studio/kit/Character.tsx").is_empty();
        c.check("app tu chuan bi du an", ok, format!("CLAUDE.md {} byte | toast: {}", rules.len(), c.app.get_toast()));
        c.side().set_tab("scripts".into());
        lib(c).invoke_load();
    });
    step!(700, |c| {
        let items: Vec<_> = lib(c).get_items().iter().map(|i| format!("{} ({})", i.title, i.sub)).collect();
        c.check("danh sach kich ban", lib(c).get_view() == "" && items.len() == 2, items.join(" | "));
        c.shot("31-kich-ban");
        lib(c).invoke_open("mau/kich-ban.md".into());
    });
    step!(700, |c| {
        c.check("trang kich ban mau", lib(c).get_view() == "template" && lib(c).get_videos().row_count() == 1 && lib(c).get_blocks().row_count() >= 3, format!("{} khoi", lib(c).get_blocks().row_count()));
        c.shot("32-mau");
        lib(c).invoke_create();
        c.check("thieu chu de thi khong gui", !c.side().get_busy() && c.last_call().0 == 0, c.app.get_toast().to_string());
        lib(c).set_topic("noi gian".into());
        lib(c).set_content("y rieng cua toi".into());
        lib(c).invoke_create();
        c.check("tao video tu mau", c.side().get_busy() && c.side().get_tab() == "chat" && lib(c).get_topic().is_empty(), "da gui".into());
    });
    step!(3000, |c| {
        let (n, _, prompt) = c.last_call();
        c.check("loi nhac tao video", n == 1 && prompt.contains("scripts/mau/kich-ban.md") && prompt.contains("noi gian") && prompt.contains("y rieng cua toi") && prompt.contains("--voice"), prompt.chars().take(90).collect());
        c.side().set_tab("scripts".into());
        lib(c).invoke_open("mau/noi-dung/a.md".into());
        c.check("xem noi dung da lam", lib(c).get_view() == "single" && lib(c).get_back_label().contains("mẫu"), lib(c).get_back_label().to_string());
        lib(c).invoke_redo();
    });
    step!(3000, |c| {
        let (n, _, prompt) = c.last_call();
        c.check("dung lai tu kich ban", n == 2 && prompt.contains("scripts/mau/noi-dung/a.md theo khung trong scripts/mau/kich-ban.md"), prompt.chars().take(90).collect());
        c.side().set_tab("scripts".into());
        lib(c).invoke_back();
        let one = lib(c).get_view().to_string();
        lib(c).invoke_back();
        c.check("quay lai 2 cap", one == "template" && lib(c).get_view() == "", format!("{one} -> danh sach"));
        c.app.invoke_row_clicked("clip.mp4".into());
    });
    step!(1500, |c| {
        c.check("clip thu vien co Hoc tu clip", c.app.get_can_learn() && !c.app.get_can_edit(), "ok".into());
        tools(c).invoke_open_learn();
        let kinds: Vec<_> = tools(c).get_rows().iter().map(|r| r.kind.to_string()).collect();
        c.check("bang hoc tu clip", tools(c).get_panel() == "learn" && kinds == ["field", "area"], format!("{kinds:?}"));
        tools(c).invoke_row_edit(0, "hoi-dap".into());
        tools(c).invoke_row_edit(1, "dong mot\ndong hai".into());
    });
    step!(700, |c| {
        c.shot("33-hoc-tu-clip");
        tools(c).invoke_panel_ok();
        c.check("gui hoc tu clip", c.side().get_busy() && tools(c).get_panel() == "", "da gui".into());
    });
    step!(3000, |c| {
        let (n, _, prompt) = c.last_call();
        c.check("loi nhac hoc tu clip", n == 3 && prompt.contains("library/clip.mp4") && prompt.contains("hoi-dap") && prompt.contains("dong mot\ndong hai"), prompt.chars().take(90).collect());
        c.app.invoke_image_key();
        c.check("nhap key an chu", c.app.get_dialog() == "text" && c.app.get_dialog_secret() && c.app.get_dialog_value().is_empty(), c.app.get_dialog_title().to_string());
        c.app.set_dialog_value("khoa-thu-123".into());
    });
    step!(600, |c| {
        c.shot("34-kho-anh");
        c.app.invoke_dialog_done(true, "sai dang !".into());
        let none = !env_dir("VS_CONFIG_DIR").join("pixabay.key").exists();
        c.check("key sai dang bi tu choi", none && c.app.get_toast_bad(), c.app.get_toast().to_string());
        c.app.invoke_image_key();
        c.app.invoke_dialog_done(true, "khoa-thu-123".into());
        let saved = std::fs::read_to_string(env_dir("VS_CONFIG_DIR").join("pixabay.key")).unwrap_or_default();
        c.check("luu key, khong giu tren giao dien", saved == "khoa-thu-123" && c.app.get_dialog_value().is_empty(), c.app.get_toast().to_string());
        c.app.invoke_new_folder();
        c.check("hop thoai khac khong an chu", !c.app.get_dialog_secret(), "ok".into());
        c.app.invoke_dialog_done(false, "".into());

        // ----- đổi dự án -----
        c.app.invoke_card_clicked("scared.mp4".into());
    });
    step!(1500, |c| {
        c.side().invoke_add_mark();
        pick(c, PathBuf::from(r"D:WorkVideoStudio"));
        c.check("cua so thu khong mo duoc du an that", c.app.get_dialog().is_empty() && c.app.get_toast().contains("cửa sổ THỬ") && c.app.get_test_mode(), c.app.get_toast().to_string());
        pick(c, env_dir("VS_FOREIGN"));
        c.check("thu muc co CLAUDE.md khac bi tu choi", c.app.get_dialog().is_empty() && c.app.get_toast().contains("CLAUDE.md"), c.app.get_toast().to_string());
        pick(c, env_dir("VS_MOVE_TO"));
        let options: Vec<_> = c.app.get_folders().iter().map(|f| f.rel.to_string()).collect();
        c.check("hoi chuyen hay chi dung", c.app.get_dialog() == "pick" && options == ["move", "use"], format!("{options:?}"));
    });
    step!(600, |c| {
        c.shot("35-doi-du-an");
        c.app.invoke_dialog_done(true, "move".into());
        let job = tools(c).get_job().to_string();
        c.say_to_claude("trong luc chuyen");
        c.check("dang chuyen thi chan claude", job.contains("chuyển dữ liệu") && !c.side().get_busy(), job);
        c.side().set_prompt("".into());
    });
    step!(5000, |c| {
        let now = c.app.get_project().to_string();
        let target = env_dir("VS_MOVE_TO");
        let moved = ["exports/scared.mp4", "library/clip.mp4", "scripts/mau/kich-ban.md", "marks.json", "CLAUDE.md"].iter().all(|f| target.join(f).is_file());
        let config = std::fs::read_to_string(env_dir("VS_CONFIG_DIR").join("config.json")).unwrap_or_default();
        c.check("chuyen du lieu va doi du an", PathBuf::from(&now) == target && moved && config.contains("chuyen-den") && c.project().join("exports/scared.mp4").is_file(), format!("{now} | {}", c.app.get_toast()));
        c.check("du an moi bat dau sach", c.app.get_now_title() == "Chưa chọn gì" && c.side().get_chat().row_count() == 0 && c.side().get_tab() == "marks" && c.app.get_cards().row_count() >= 1, format!("chat={}", c.side().get_chat().row_count()));
        c.app.invoke_card_clicked("scared.mp4".into());
    });
    step!(1500, |c| {
        c.check("danh dau di theo du an", c.side().get_marks().row_count() == 1, format!("{} danh dau", c.side().get_marks().row_count()));
        pick(c, c.project());
        c.app.invoke_dialog_done(true, "use".into());
    });
    step!(1500, |c| {
        let back = PathBuf::from(c.app.get_project().to_string()) == c.project();
        c.check("chi dung, quay lai du an cu", back && c.app.get_now_title() == "Chưa chọn gì", c.app.get_project().to_string());
        small_window(c);
        c.app.invoke_row_clicked("clip.mp4".into());
        c.side().set_tab("marks".into());
    });
    step!(1500, |c| {
        c.shot("36-nho-thu-vien");
        c.app.invoke_card_clicked("khong-canh.mp4".into());
    });
    step!(1500, |c| {
        c.shot("37-nho-ban-dung");
        c.side().set_tab("scripts".into());
        lib(c).invoke_open("mau/kich-ban.md".into());
    });
    step!(900, |c| {
        c.shot("38-nho-mau");
    });
}

fn studio_steps(list: &mut Vec<Step>) {
    macro_rules! step {
        ($wait:expr, |$c:ident| $body:block) => {
            list.push(($wait, Box::new(move |$c: &mut Ctx| $body)))
        };
    }
    fn st(c: &Ctx) -> Studio<'_> {
        c.app.global::<Studio>()
    }
    fn count(c: &Ctx) -> (usize, usize) {
        (st(c).get_scenes().row_count(), st(c).get_blocks().row_count())
    }
    fn prop(c: &Ctx, key: &str) -> String {
        st(c).get_props().iter().find(|r| r.key == key).map(|r| r.value.to_string()).unwrap_or_default()
    }
    fn block_of(c: &Ctx, color: i32) -> Option<crate::Block> {
        st(c).get_blocks().iter().find(|b| b.color == color)
    }
    fn film_files(c: &Ctx) -> Vec<String> {
        std::fs::read_dir(c.project().join("films")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".json")).collect()
    }
    fn tts_link(c: &Ctx) -> PathBuf {
        c.project().join(".studio/tts")
    }

    step!(5000, |c| {
        let size = st(c).get_frame().size();
        let thumbs = st(c).get_scenes().iter().filter(|s| s.thumb.size().width > 0).count();
        c.check("mo thang Studio voi phim mau", c.app.get_mode() == "studio" && count(c).0 == 5 && count(c).1 >= 22 && size.width == 960 && thumbs == 5, format!("canh/doan={:?} khung={}x{} anh nho={thumbs} | {}", count(c), size.width, size.height, st(c).get_title()));
        c.check("chua sua thi chua ghi file", film_files(c).is_empty(), format!("{:?}", film_files(c)));
        st(c).invoke_seek(1.2);
    });
    step!(900, |c| {
        c.shot("51-studio");
        // ----- chuột thật: kéo nhân vật trên khung hình -----
        c.drag((627.0, 450.0), (727.0, 450.0));
    });
    step!(700, |c| {
        let x: f32 = prop(c, "x").parse().unwrap_or(0.0);
        c.check("chuot that: keo nhan vat tren khung", st(c).get_selected_label().contains("Cô Linh") && x > 0.38 && x < 0.48, format!("x={x} | {}", st(c).get_selected_label()));
        st(c).invoke_undo();
    });
    step!(500, |c| {
        let title = block_of(c, 0).unwrap_or_default();
        c.drag((200.0, 724.0), (178.0, 724.0));
        let moved = st(c).get_blocks().iter().find(|b| b.id == title.id).map_or(0.0, |b| b.from);
        c.check("chuot that: keo doan tren timeline", moved.abs() < 0.02 && title.from > 0.29, format!("{:.2} -> {moved:.2}", title.from));
        st(c).invoke_undo();
    });
    step!(500, |c| {
        let title = block_of(c, 0).unwrap_or_default();
        let right = 90.0 + (title.from + title.len) * 44.0 - 5.0;
        c.drag((right, 724.0), (right - 88.0, 724.0));
        let shorter = st(c).get_blocks().iter().find(|b| b.id == title.id).map_or(0.0, |b| b.len);
        c.check("chuot that: keo mep de ngan lai", (title.len - shorter - 2.0).abs() < 0.1, format!("{:.2} -> {shorter:.2}", title.len));
        st(c).invoke_undo();
    });
    step!(500, |c| {
        c.drag((310.0, 651.0), (310.0, 651.0));
        c.check("chuot that: bam thuoc gio de tua", (st(c).get_time() - 5.0).abs() < 0.3, format!("{:.2}s", st(c).get_time()));
        st(c).invoke_seek(1.2);
        st(c).invoke_lib_open("nhan-vat".into());
    });
    step!(2000, |c| {
        let ready = st(c).get_cards().iter().filter(|k| k.thumb.size().width > 0).count();
        c.check("kho nhan vat co anh", st(c).get_cards().row_count() == 8 && ready == 8, format!("{ready}/8"));
        st(c).invoke_canvas_down(0.3, 0.7);
        st(c).invoke_canvas_up();
        c.check("bam nhan vat tren khung hinh", st(c).get_selected_label().contains("Nhân vật · Cô Linh") && !prop(c, "expression").is_empty() && !st(c).get_can_undo(), format!("{} hoan tac duoc={}", st(c).get_selected_label(), st(c).get_can_undo()));
        st(c).invoke_canvas_down(0.3, 0.7);
        st(c).invoke_canvas_move(0.45, 0.72);
        st(c).invoke_canvas_up();
        let x: f32 = prop(c, "x").parse().unwrap_or(0.0);
        c.check("keo nhan vat", (x - 0.45).abs() < 0.01 && st(c).get_can_undo(), format!("x={x}"));
    });
    step!(1500, |c| {
        c.shot("52-chon-keo");
        st(c).invoke_undo();
        let x: f32 = prop(c, "x").parse().unwrap_or(0.0);
        c.check("hoan tac ca luot keo mot lan", (x - 0.3).abs() < 0.01, format!("x={x}"));
        let before = count(c).1;
        st(c).invoke_prop_button("them-loi".into());
        c.check("them loi cho nhan vat", count(c).1 == before + 1 && prop(c, "actor") == "Cô Linh", prop(c, "actor"));
        st(c).invoke_prop_set("text".into(), "Chào các bạn nhé.".into());
        c.check("sua loi tren bang thuoc tinh", st(c).get_blocks().iter().any(|b| b.label == "Chào các bạn nhé."), "ok".into());
        st(c).invoke_delete();
        c.check("xoa muc dang chon", count(c).1 == before && !st(c).get_has_selection(), format!("{:?}", count(c)));
        let title = block_of(c, 0).unwrap_or_default();
        st(c).invoke_block_down(title.id);
        st(c).invoke_block_drag(title.id, true, -2.0);
        let shorter = st(c).get_blocks().iter().find(|b| b.id == title.id).map_or(0.0, |b| b.len);
        c.check("keo mep doan tren timeline", (title.len - shorter - 2.0).abs() < 0.01, format!("{:.2} -> {shorter:.2}", title.len));
        st(c).invoke_block_drag(title.id, false, 1.0);
        let moved = st(c).get_blocks().iter().find(|b| b.id == title.id).map_or(0.0, |b| b.from);
        c.check("keo doi cho tren timeline", (moved - title.from - 1.0).abs() < 0.01, format!("{:.2} -> {moved:.2}", title.from));
        st(c).invoke_seek(2.5);
        st(c).invoke_split();
        c.check("tach canh", count(c).0 == 6 && (st(c).get_total() - 25.0).abs() < 0.01, format!("{:?} tong {:.2}", count(c), st(c).get_total()));
        st(c).invoke_undo();
        st(c).invoke_scene_down(1);
        st(c).invoke_duplicate();
        c.check("nhan ban canh", count(c).0 == 6, format!("{:?}", count(c)));
        st(c).invoke_delete();
        c.check("xoa canh", count(c).0 == 5, format!("{:?}", count(c)));
        st(c).invoke_scene_drag(0, 1.0);
        c.check("keo dai canh", (st(c).get_total() - 26.0).abs() < 0.01, format!("{:.2}", st(c).get_total()));
        st(c).invoke_add_scene();
        st(c).invoke_lib_open("boi-canh".into());
        st(c).invoke_lib_pick("ban-dem".into());
        c.check("doi boi canh", prop(c, "canh.nen") == "Ban đêm", prop(c, "canh.nen"));
        st(c).invoke_lib_open("nhan-vat".into());
        st(c).invoke_lib_pick("ong-cu".into());
        c.check("them nhan vat tu kho", st(c).get_selected_label().contains("Ông cụ"), st(c).get_selected_label().to_string());
        st(c).invoke_lib_open("do-vat".into());
        st(c).invoke_lib_pick("cay".into());
        c.check("them do vat tu kho", st(c).get_selected_label().contains("Cái cây"), st(c).get_selected_label().to_string());
    });
    step!(2500, |c| {
        c.shot("53-them-tu-kho");
        let files = film_files(c);
        let saved = files.first().map(|f| String::from_utf8_lossy(&c.file(&format!("films/{f}"))).to_string()).unwrap_or_default();
        c.check("tu luu phim", files.len() == 1 && saved.contains("ban-dem") && saved.contains("ong-cu") && st(c).get_films().row_count() == 1, format!("{files:?}"));
        // sửa file từ bên ngoài, như khi Claude chỉnh phim
        if let Some(f) = files.first() {
            let _ = std::fs::write(c.project().join("films").join(f), saved.replace("4 cách nói cảm ơn", "Tên sửa từ ngoài"));
        }
    });
    step!(2500, |c| {
        c.check("tu nap lai khi file bi sua", st(c).get_title().contains("Tên sửa từ ngoài") && st(c).get_can_undo(), st(c).get_title().to_string());
        st(c).invoke_undo();
        // chọn bớt cảnh cho phần giọng đọc chạy nhanh: giữ 2 cảnh đầu
        for _ in 0..4 {
            st(c).invoke_scene_down(2);
            st(c).invoke_delete();
        }
        c.check("con 2 canh", count(c).0 == 2, format!("{:?}", count(c)));
        let real = std::env::var("VS_TTS_REAL").unwrap_or_default();
        // không có VS_TTS_REAL: thử bộ giọng đi kèm app, dự án chỉ có tts.py như máy mới
        let linked = if real.is_empty() {
            let pack = std::env::var(crate::studio_media::PACK_ENV).unwrap_or_default();
            let ok = !pack.is_empty() && std::fs::create_dir_all(tts_link(c)).and_then(|()| std::fs::write(tts_link(c).join("tts.py"), include_str!("../assets/tts.py"))).is_ok();
            c.check("dung bo giong di kem app", ok, pack);
            ok
        } else {
            std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(tts_link(c).as_os_str().to_string_lossy().replace('/', "\\")).arg(&real).output().is_ok_and(|o| o.status.success())
        };
        c.check("co bo giong de tao tieng", linked, if real.is_empty() { "goi di kem".into() } else { "junction".into() });
        st(c).invoke_make_voices();
        c.check("dang tao giong", tools_job(c).contains("tạo giọng"), tools_job(c));
    });
    for _ in 0..30 {
        step!(3000, |c| {
            let toast = c.app.get_toast().to_string();
            if !toast.is_empty() {
                c.say(format!("     thong bao: {toast}"));
            }
        });
    }
    step!(100, |c| {
        let toast = c.app.get_toast().to_string();
        let voices = std::fs::read_dir(c.project().join("films/voice")).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "wav")).count();
        c.check("tao giong that xong", tools_job(c).is_empty() && voices == 2, format!("{voices} file tieng | viec={:?} | {toast}", tools_job(c)));
        st(c).invoke_to_start();
        st(c).invoke_toggle_play();
    });
    step!(3000, |c| {
        let t = st(c).get_time();
        c.check("phat thu co tieng", st(c).get_playing() && t > 1.8 && t < 3.6, format!("sau 3 s o {t:.2}s"));
        c.shot("54-dang-phat");
        st(c).invoke_toggle_play();
        let _ = std::fs::remove_dir(tts_link(c)); // chỉ gỡ liên kết, không đụng thư mục thật
        let packed = std::env::var("VS_TTS_REAL").unwrap_or_default().is_empty();
        c.check("go lien ket giong", !tts_link(c).exists() || (packed && !tts_link(c).join("venv").exists()), if packed { "khong cai gi them vao du an".into() } else { "da go".to_string() });
        st(c).invoke_export_video();
    });
    step!(45000, |c| {
        let videos: Vec<String> = std::fs::read_dir(c.project().join("exports")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        c.check("xuat video", videos.iter().any(|v| v.ends_with(".mp4")) && tools_job(c).is_empty(), format!("{videos:?} | {}", c.app.get_toast()));
        if std::env::var("VS_TTS_REAL").unwrap_or_default().is_empty() {
            // bản đóng gói: nhận lại lời từ chính video vừa xuất, dự án chỉ có stt.py như máy mới
            let dir = c.project().join(".studio/stt");
            let _ = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join("stt.py"), include_str!("../assets/stt.py")));
            let video = videos.iter().find(|v| v.ends_with(".mp4")).map(|v| c.project().join("exports").join(v)).unwrap_or_default();
            let heard = crate::subs::transcribe(&c.project(), &video);
            let ok = heard.as_ref().is_ok_and(|l| !l.is_empty()) && !dir.join("venv").exists() && !dir.join("models").exists();
            c.check("nhan giong bang bo di kem app", ok, heard.map(|l| l.iter().map(|x| x.text.clone()).collect::<Vec<_>>().join(" | ")).unwrap_or_else(|x| x));
        }
        st(c).invoke_lib_open("du-an".into());
        st(c).invoke_film_new();
    });
    step!(1500, |c| {
        c.check("phim trong moi", count(c).0 == 1 && st(c).get_films().row_count() == 2, format!("{:?} phim={}", count(c), st(c).get_films().row_count()));
        c.app.set_mode("video".into());
    });
    step!(900, |c| {
        c.shot("55-tab-video");
        c.check("tab Video van con", c.app.get_cards().row_count() >= 1, c.app.get_export_count().to_string());
        c.app.set_mode("studio".into());
        let name = st(c).get_films().iter().find(|f| !f.current).map(|f| f.name).unwrap_or_default();
        st(c).invoke_film_open(name);
        small_window(c);
    });
    step!(1500, |c| {
        st(c).invoke_canvas_down(0.3, 0.75);
        st(c).invoke_canvas_up();
    });
    step!(1200, |c| {
        c.shot("56-cua-so-nho");
    });
}

fn tools_job(c: &Ctx) -> String {
    c.app.global::<Tools>().get_job().to_string()
}

/// Luồng "chọn hướng trước": gửi ý tưởng, nhận các hướng, gõ lựa chọn, Claude ghi phim. Dùng với Claude giả (VS_CLAUDE).
fn flow_steps(list: &mut Vec<Step>) {
    macro_rules! step {
        ($wait:expr, |$c:ident| $body:block) => {
            list.push(($wait, Box::new(move |$c: &mut Ctx| $body)))
        };
    }
    fn st(c: &Ctx) -> Studio<'_> {
        c.app.global::<Studio>()
    }
    step!(3000, |c| {
        c.app.set_mode("studio".into());
        small_window(c);
        st(c).invoke_lib_open("du-an".into());
        st(c).set_idea("kể chuyện Thánh Gióng 1 phút".into());
        st(c).set_idea_choose(true);
        c.shot("57a-truoc-khi-gui");
        st(c).invoke_claude_write();
    });
    step!(4500, |c| {
        let text = st(c).get_outline_text().to_string();
        c.check("de xuat huong: dang cho chon, hien ngay trong khung", st(c).get_outline_waiting() && text.contains("HƯỚNG 2") && st(c).get_idea().is_empty(), format!("cho={} | {} ky tu", st(c).get_outline_waiting(), text.chars().count()));
        c.shot("57b-chon-huong");
        st(c).set_idea("hướng 2, hook B, kết vui hơn".into());
        st(c).invoke_claude_write();
    });
    step!(5000, |c| {
        let made: Vec<String> = std::fs::read_dir(c.project().join("films")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("ke-chuyen")).collect();
        c.check("gui lua chon: ket thuc cho, Claude ghi phim va app mo no", !st(c).get_outline_waiting() && !made.is_empty() && st(c).get_title().contains("Phim giả"), format!("{made:?} | {}", st(c).get_title()));
        c.shot("58-sau-khi-chon");
    });
}
