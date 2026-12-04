// Chạy `claude -p` trong thư mục dự án (cùng tham số với app Tauri), đẩy từng dòng stream-json về giao diện
// và giữ video đã xuất khỏi bị ghi đè hoặc xoá mất.
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::UNIX_EPOCH;

const ALLOWED: &str = "Read,Edit,Write,Glob,Grep,Skill,Bash(npx:*),Bash(npm:*),Bash(node:*),Bash(ffmpeg:*),Bash(ffprobe:*),Bash(python:*),Bash(py:*),WebSearch,WebFetch";

pub enum Event {
    Line(String),
    Protected(Vec<Kept>),
    Done { code: i32, errors: String },
}

#[derive(Default)]
struct Shared {
    pid: Option<u32>,
    stop: bool,
}

pub struct Run {
    shared: Arc<Mutex<Shared>>,
    worker: Option<JoinHandle<()>>,
    pub events: Receiver<Event>,
}

pub(crate) fn hidden(program: &str) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Dừng cả cây tiến trình: claude có thể đang chạy node/ffmpeg bên dưới.
fn kill_tree(pid: u32) {
    let _ = hidden("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

pub fn start(project: PathBuf, program: String, prompt: String, session: String) -> Run {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let (tx, events) = channel();
    let state = shared.clone();
    // sao lưu exports có thể mất vài giây nên làm trong luồng này, không chặn cửa sổ
    let worker = std::thread::spawn(move || {
        let before = snapshot_exports(&project);
        let (code, errors) = run(&project, &program, &prompt, &session, &state, |line| {
            let _ = tx.send(Event::Line(line));
        });
        state.lock().unwrap().pid = None;
        let moved = protect_exports(&project, &before);
        if !moved.is_empty() {
            let _ = tx.send(Event::Protected(moved));
        }
        let _ = tx.send(Event::Done { code, errors });
    });
    Run { shared, worker: Some(worker), events }
}

fn run(project: &Path, program: &str, prompt: &str, session: &str, state: &Mutex<Shared>, mut line: impl FnMut(String)) -> (i32, String) {
    if state.lock().unwrap().stop {
        return (-1, String::new());
    }
    let mut cmd = hidden(program);
    cmd.current_dir(project).args(["-p", "--output-format", "stream-json", "--verbose", "--permission-mode", "acceptEdits", "--allowedTools", ALLOWED]);
    if !session.is_empty() {
        cmd.args(["--resume", session]);
    }
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(x) => return (-1, format!("Không chạy được lệnh claude ({x}). Claude Code đã cài và đăng nhập chưa?")),
    };
    {
        let mut s = state.lock().unwrap();
        s.pid = Some(child.id());
        if s.stop {
            kill_tree(child.id()); // bấm Dừng đúng lúc đang khởi động
        }
    }
    // đọc stderr song song, kẻo đầy bộ đệm thì claude đứng
    let stderr = child.stderr.take().map(|pipe| std::thread::spawn(move || BufReader::new(pipe).lines().map_while(Result::ok).collect::<Vec<_>>().join("\n")));
    if let Some(mut stdin) = child.stdin.take() {
        if let Err(x) = stdin.write_all(prompt.as_bytes()) {
            kill_tree(child.id());
            let _ = child.wait();
            return (-1, format!("Không gửi được yêu cầu cho claude: {x}"));
        }
    }
    if let Some(out) = child.stdout.take() {
        BufReader::new(out).lines().map_while(Result::ok).for_each(&mut line);
    }
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
    (code, stderr.and_then(|t| t.join().ok()).unwrap_or_default())
}

impl Run {
    pub fn stop(&self) {
        let mut s = self.shared.lock().unwrap();
        s.stop = true;
        if let Some(pid) = s.pid {
            kill_tree(pid);
        }
    }

    /// Dùng khi đóng app: dừng claude rồi chờ khôi phục xong video cũ mới thoát.
    pub fn stop_and_wait(mut self) {
        self.stop();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

// ---------- Đọc stream-json ----------

#[derive(Debug, PartialEq)]
pub enum Part {
    Text(String),
    Tool(String),
    Error(String),
}

/// Một dòng stream-json -> (session_id nếu có, các mục cần hiện trong khung chat).
pub fn parse_line(line: &str) -> (Option<String>, Vec<Part>) {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(line) else { return (None, Vec::new()) };
    let session = j["session_id"].as_str().map(str::to_string);
    let mut parts = Vec::new();
    if j["type"] == "assistant" {
        for b in j["message"]["content"].as_array().into_iter().flatten() {
            if b["type"] == "text" {
                let text = b["text"].as_str().unwrap_or("").trim();
                if !text.is_empty() {
                    parts.push(Part::Text(plain(text)));
                }
            } else if b["type"] == "tool_use" {
                let name = b["name"].as_str().unwrap_or("công cụ");
                let target = ["file_path", "command", "pattern", "skill", "path"].iter().find_map(|k| b["input"][k].as_str().filter(|s| !s.is_empty()));
                let target: String = target.map(|t| format!(" · {}", t.replace('\n', " ").chars().take(90).collect::<String>())).unwrap_or_default();
                parts.push(Part::Tool(format!("{name}{target}")));
            }
        }
    } else if j["type"] == "result" && j["is_error"] == true {
        parts.push(Part::Error(j["result"].as_str().unwrap_or("Claude báo lỗi.").to_string()));
    }
    (session, parts)
}

/// Slint không hiển thị markdown: bỏ dấu đậm và dấu mã, giữ nguyên phần còn lại.
fn plain(s: &str) -> String {
    s.replace("**", "").replace('`', "")
}

// ---------- Bảo vệ video đã xuất khỏi bị ghi đè (chép từ app Tauri) ----------

fn mtime_ms(m: &fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn snap_path(project: &Path, name: &str, len: u64, mt: u64) -> PathBuf {
    project.join(".studio/snapshots").join(format!("{mt}-{len}-{name}"))
}

/// Trước mỗi lượt chạy: ghi nhớ và sao lưu tạm mọi file trong `exports/` (chỉ cấp trên cùng).
pub fn snapshot_exports(project: &Path) -> HashMap<String, (u64, u64)> {
    let mut map = HashMap::new();
    let _ = fs::create_dir_all(project.join(".studio/snapshots"));
    let Ok(rd) = fs::read_dir(project.join("exports")) else { return map };
    for ent in rd.flatten() {
        let Ok(meta) = ent.metadata() else { continue };
        let name = ent.file_name().to_string_lossy().to_string();
        if !meta.is_file() || name.starts_with('.') {
            continue;
        }
        let (len, mt) = (meta.len(), mtime_ms(&meta));
        let sp = snap_path(project, &name, len, mt);
        if !sp.exists() {
            let _ = fs::copy(ent.path(), &sp);
        }
        map.insert(name, (len, mt));
    }
    map
}

/// Tên bản kế tiếp còn trống: `ten.mp4` -> `ten-v2.mp4`, `ten-v2.mp4` -> `ten-v3.mp4`.
fn next_version_name(ex: &Path, name: &str) -> String {
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    let base = match stem.rfind("-v") {
        Some(i) if !stem[i + 2..].is_empty() && stem[i + 2..].chars().all(|c| c.is_ascii_digit()) => stem[..i].to_string(),
        _ => stem,
    };
    let mut n = 2;
    loop {
        let cand = format!("{base}-v{n}{ext}");
        if !ex.join(&cand).exists() {
            return cand;
        }
        n += 1;
    }
}

/// Việc đã làm với một video cũ bị đụng tới.
#[derive(Debug)]
pub enum Kept {
    /// (tên gốc, tên bản mới)
    Version(String, String),
    /// bị xoá và đã khôi phục
    Restored(String),
    /// không khôi phục được; kèm chỗ còn bản sao lưu nếu có
    Failed(String, Option<PathBuf>),
}

/// Sau lượt chạy: file cũ bị ghi đè thì nội dung mới sang bản `-vN` và khôi phục file gốc; file bị xoá thì khôi phục.
/// Không đổi tên file: trình phát (ffmpeg) đang mở video thì Windows cấm đổi tên, nhưng vẫn cho chép đè.
pub fn protect_exports(project: &Path, before: &HashMap<String, (u64, u64)>) -> Vec<Kept> {
    let ex = project.join("exports");
    let mut out = Vec::new();
    for (name, &(len, mt)) in before {
        let p = ex.join(name);
        let sp = snap_path(project, name, len, mt);
        let now = fs::metadata(&p).ok().map(|m| (m.len(), mtime_ms(&m)));
        if now == Some((len, mt)) {
            let _ = fs::remove_file(&sp);
            continue;
        }
        if !sp.exists() {
            out.push(Kept::Failed(name.clone(), None));
            continue;
        }
        let done = if now.is_some() {
            let newname = next_version_name(&ex, name);
            // chép bản mới ra trước; chỉ khi chép xong mới được đè bản gốc trở lại
            fs::copy(&p, ex.join(&newname)).and_then(|_| fs::copy(&sp, &p)).map(|_| Kept::Version(name.clone(), newname))
        } else {
            fs::copy(&sp, &p).map(|_| Kept::Restored(name.clone()))
        };
        match done {
            Ok(kept) => {
                out.push(kept);
                let _ = fs::remove_file(&sp);
            }
            // giữ bản sao lưu để còn cứu được bằng tay
            Err(_) => out.push(Kept::Failed(name.clone(), Some(sp))),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_stream_json() {
        let (s, p) = parse_line(r#"{"type":"assistant","session_id":"abc","message":{"content":[{"type":"text","text":" **Xong** `a.mp4` "},{"type":"tool_use","name":"Bash","input":{"command":"ffprobe\nx"}},{"type":"text","text":"  "}]}}"#);
        assert_eq!(s.as_deref(), Some("abc"));
        assert_eq!(p, [Part::Text("Xong a.mp4".into()), Part::Tool("Bash · ffprobe x".into())]);
        let (_, p) = parse_line(r#"{"type":"result","is_error":true,"result":"hỏng"}"#);
        assert_eq!(p, [Part::Error("hỏng".into())]);
        assert_eq!(parse_line("khong phai json"), (None, vec![]));
        let long = format!(r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","name":"Read","input":{{"file_path":"{}"}}}}]}}}}"#, "ă".repeat(200));
        assert_eq!(parse_line(&long).1, [Part::Tool(format!("Read · {}", "ă".repeat(90)))]);
    }

    /// Gọi claude thật (tốn một lượt dùng rất nhỏ): `cargo test --release --offline that -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn goi_claude_that() {
        let dir = std::env::temp_dir().join(format!("vs-slint-claude-that-{}", std::process::id()));
        fs::create_dir_all(dir.join("exports")).unwrap();
        let ask = |prompt: &str, session: &str| {
            let run = start(dir.clone(), "claude".into(), prompt.into(), session.into());
            let (mut id, mut texts) = (String::new(), Vec::new());
            loop {
                match run.events.recv_timeout(std::time::Duration::from_secs(90)).expect("claude không trả lời") {
                    Event::Line(l) => {
                        let (s, parts) = parse_line(&l);
                        id = s.unwrap_or(id);
                        texts.extend(parts);
                    }
                    Event::Done { code, errors } => {
                        assert_eq!(code, 0, "{errors} {texts:?}");
                        return (id, texts);
                    }
                    Event::Protected(_) => panic!("không được đụng exports"),
                }
            }
        };
        let (session, first) = ask("Nhớ mật hiệu là XOAI. Chỉ trả lời đúng một chữ: OK", "");
        let (_, second) = ask("Mật hiệu là gì? Chỉ trả lời đúng một chữ.", &session);
        println!("phien={session} lan1={first:?} lan2={second:?}");
        assert!(!session.is_empty() && format!("{second:?}").to_uppercase().contains("XOAI"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_bi_de_hoac_xoa_duoc_giu_lai() {
        let dir = std::env::temp_dir().join(format!("vs-slint-protect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let ex = dir.join("exports");
        fs::create_dir_all(&ex).unwrap();
        fs::write(ex.join("a.mp4"), b"original").unwrap();
        fs::write(ex.join("b.mp4"), b"untouched").unwrap();
        fs::write(ex.join("c-v2.mp4"), b"v2 original").unwrap();
        let before = snapshot_exports(&dir);
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(ex.join("a.mp4"), b"CLAUDE OVERWROTE THIS").unwrap();
        fs::write(ex.join("c-v2.mp4"), b"v2 overwritten!").unwrap();
        fs::remove_file(ex.join("b.mp4")).unwrap();
        fs::write(ex.join("new.mp4"), b"fresh").unwrap();
        // a.mp4 đang được trình phát (ffmpeg) mở: cho đọc/ghi chung nhưng không cho đổi tên
        #[cfg(windows)]
        let _playing = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new().read(true).share_mode(3).open(ex.join("a.mp4")).unwrap()
        };
        let moved = protect_exports(&dir, &before);
        for (f, want) in [("a.mp4", "original"), ("a-v2.mp4", "CLAUDE OVERWROTE THIS"), ("c-v2.mp4", "v2 original"), ("c-v3.mp4", "v2 overwritten!"), ("b.mp4", "untouched"), ("new.mp4", "fresh")] {
            assert_eq!(fs::read_to_string(ex.join(f)).unwrap(), want, "{f}");
        }
        assert_eq!(moved.len(), 3);
        assert!(!moved.iter().any(|k| matches!(k, Kept::Failed(..))), "{moved:?}");
        assert_eq!(fs::read_dir(dir.join(".studio/snapshots")).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
