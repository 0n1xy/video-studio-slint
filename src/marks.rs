// Đánh dấu chỗ chưa ổn (marks.json, dùng chung định dạng với app Tauri) và các lời nhắc gửi cho Claude.
use crate::library::{self, Scene};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct Mark {
    pub id: String,
    pub root: String,
    pub file: String,
    pub t: f64,
    pub note: String,
    pub frame: Option<String>,
    pub status: String,
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_string()
}

fn from_json(v: &Value) -> Mark {
    Mark { id: text(v, "id"), root: text(v, "root"), file: text(v, "file"), t: v["t"].as_f64().unwrap_or(0.0), note: text(v, "note"), frame: v["frame"].as_str().map(str::to_string), status: text(v, "status") }
}

/// Chưa có file thì rỗng. File hỏng thì báo lỗi và KHÔNG ghi đè, để không mất đánh dấu cũ.
fn read_raw(project: &Path) -> Result<Vec<Value>, String> {
    match fs::read_to_string(project.join("marks.json")) {
        Ok(s) => serde_json::from_str(s.trim_start_matches('\u{feff}')).map_err(|x| format!("File marks.json bị lỗi, app không đụng vào nó: {x}")),
        Err(x) if x.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(x) => Err(format!("Không đọc được marks.json: {x}")),
    }
}

fn write_raw(project: &Path, items: &[Value]) -> Result<(), String> {
    let s = serde_json::to_string_pretty(items).map_err(|x| x.to_string())?;
    fs::write(project.join("marks.json"), s).map_err(|x| format!("Không ghi được marks.json: {x}"))
}

pub fn list(project: &Path) -> Result<Vec<Mark>, String> {
    Ok(read_raw(project)?.iter().map(from_json).collect())
}

pub fn frame_path(project: &Path, frame: &str) -> Option<PathBuf> {
    library::safe_join(&project.join(".studio"), frame).ok()
}

/// Thêm đánh dấu tại giây `t`, lưu kèm ảnh khung hình cho Claude xem. Trả về id.
pub fn add(project: &Path, root: &str, file: &str, t: f64) -> Result<String, String> {
    let video = library::safe_join(&project.join(root), file)?;
    let mut items = read_raw(project)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let id = now.to_string();
    let frame_rel = format!("frames/{id}.jpg");
    let _ = fs::create_dir_all(project.join(".studio/frames"));
    let out = project.join(".studio").join(&frame_rel);
    // shortcut: ffmpeg chạy ngay trên luồng giao diện (tua trước -i nên nhanh); chậm thấy rõ thì chuyển sang luồng nền
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-v", "error", "-ss", &format!("{:.3}", t.max(0.0)), "-i"])
        .arg(&video)
        .args(["-frames:v", "1", "-vf", "scale='min(720,iw)':-2", "-q:v", "3"])
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let ok = cmd.status().is_ok_and(|s| s.success()) && out.is_file();
    items.push(json!({ "id": id, "root": root, "file": file, "t": t, "note": "", "frame": ok.then_some(frame_rel), "status": "open", "created": now }));
    write_raw(project, &items)?;
    Ok(id)
}

/// Đổi một trường chữ (`note` hoặc `status`); các trường khác trong file giữ nguyên.
pub fn update(project: &Path, id: &str, key: &str, value: &str) -> Result<(), String> {
    let mut items = read_raw(project)?;
    let Some(m) = items.iter_mut().find(|m| m["id"] == id) else { return Ok(()) };
    m[key] = json!(value);
    write_raw(project, &items)
}

pub fn remove(project: &Path, id: &str) -> Result<(), String> {
    let mut items = read_raw(project)?;
    let frame = items.iter().find(|m| m["id"] == id).and_then(|m| m["frame"].as_str().map(str::to_string));
    items.retain(|m| m["id"] != id);
    write_raw(project, &items)?;
    // marks.json có thể bị sửa tay: chỉ xoá ảnh nằm trong .studio/frames
    if let Some(p) = frame.filter(|f| f.starts_with("frames/")).and_then(|f| frame_path(project, &f)) {
        let _ = fs::remove_file(p);
    }
    Ok(())
}

pub fn status_label(status: &str) -> &str {
    match status {
        "open" => "Mới",
        "sent" => "Đã gửi",
        "done" => "Đã xong",
        other => other,
    }
}

pub fn fmt_time(t: f64) -> String {
    format!("{}:{:04.1}", (t / 60.0) as u64, t % 60.0)
}

pub fn scene_at(scenes: &[Scene], t: f64) -> Option<&Scene> {
    scenes.iter().find(|s| t >= s.start && t < s.end).or_else(|| scenes.last().filter(|s| t >= s.end))
}

// ---------- Lời nhắc (giữ nguyên câu chữ của app Tauri, project CLAUDE.md dựa vào đó) ----------

pub fn marks_prompt(root: &str, rel: &str, open: &[Mark], scenes: &[Scene]) -> String {
    let lines: Vec<String> = open
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let scene = scene_at(scenes, m.t).map_or(String::new(), |s| {
                let words = if s.text.is_empty() { String::new() } else { format!(", lời: \"{}\"", s.text) };
                format!(" [cảnh \"{}\" {:.1}–{:.1}s{words}]", s.name, s.start, s.end)
            });
            let note = if m.note.trim().is_empty() { "(không ghi chú, hãy xem ảnh khung hình và tự nhận định)" } else { m.note.trim() };
            let frame = m.frame.as_ref().map_or(String::new(), |f| format!("\n   ảnh khung hình: .studio/{f}"));
            format!("{}. {}{scene} — {note}{frame}", i + 1, fmt_time(m.t))
        })
        .collect();
    format!(
        "Tôi vừa xem video `{root}/{rel}` và đánh dấu các chỗ chưa ổn:\n\n{}\n\nHãy xem ảnh khung hình, tìm nguyên nhân từng chỗ, sửa rồi dựng lại thành bản mới trong exports/ (đặt tên có hậu tố -v2, -v3…, không ghi đè bản cũ). Nếu ghi chú chưa đủ rõ để biết sửa thế nào thì hỏi lại tôi trước khi sửa. Cuối cùng báo ngắn gọn: đã đổi gì ở giây nào.",
        lines.join("\n")
    )
}

/// Gắn vào MỌI yêu cầu để Claude dựng đúng giọng và đúng khung đã chọn.
pub fn voice_line(voice: &str) -> String {
    if voice == "auto" {
        return String::new();
    }
    format!("\n\n[Giọng đọc đã chọn trong app: \"{voice}\". Dùng đúng giọng này cho lời đọc (python .studio/tts/tts.py --voice \"{voice}\" …), không tự đổi sang giọng khác.]")
}

pub fn ratio_line(ratio: &str) -> String {
    if ratio.is_empty() {
        return String::new(); // chưa chọn: để ý tưởng/phong cách tự quyết, không ép khung
    }
    let (label, w, h) = if ratio == "16:9" { ("ngang", 1920, 1080) } else { ("dọc", 1080, 1920) };
    format!("\n\n[Khung hình đã chọn trong app: \"{ratio}\" ({label}, {w}×{h}). Dựng đúng khung này (Remotion width={w}, height={h}), bố cục chữ/nhân vật/phụ đề theo khung này, không tự đổi sang khung khác. Nếu dựng cùng video ở khung còn lại thì lưu thành file tên khác, hậu tố -{}.]", ratio.replace(':', "x"))
}

pub fn silent_prompt(name: &str, why: &str) -> String {
    format!("Video `exports/{name}` {why}. Quy tắc bắt buộc của dự án: mọi video phải có tiếng ngay từ lần dựng đầu. Hãy thêm lời đọc (và nhạc nền nếu có trong library/) theo hướng dẫn trong CLAUDE.md, render lại thành bản mới (hậu tố -v2…), tự kiểm tra bằng ffprobe và volumedetect rồi báo số đo.")
}

pub fn voice_change_prompt(rel: &str, voice: &str) -> String {
    format!("Đổi giọng đọc của video exports/{rel} sang giọng \"{voice}\". Giữ nguyên lời đọc, hình ảnh, nhịp cảnh và chữ trên màn hình; chỉ tạo lại giọng đọc rồi dựng bản mới trong exports/ với tên chưa tồn tại. Có file .scenes.json của video cũ thì tạo file tương ứng cho bản mới.")
}

pub fn scenes_prompt(root: &str, rel: &str) -> String {
    let stem = rel.rsplit_once('.').map_or(rel, |(s, _)| s);
    format!("Hãy lập danh sách cảnh cho video `{root}/{rel}`: tìm dự án Remotion đã dựng nó trong work/, đọc các Sequence/thời lượng thật, rồi ghi file `{root}/{stem}.scenes.json` đúng định dạng trong CLAUDE.md (mục Danh sách cảnh). Đối chiếu tổng thời lượng với ffprobe. Không dựng lại video, chỉ ghi file này.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn them_sua_xoa_giu_truong_la_va_khong_de_len_file_hong() {
        let dir = std::env::temp_dir().join(format!("vs-slint-marks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("exports")).unwrap();
        assert!(list(&dir).unwrap().is_empty());
        fs::write(dir.join("marks.json"), r#"[{"id":"1","root":"exports","file":"a.mp4","t":1.5,"note":"","frame":"../marks.json","status":"open","created":7,"la":true}]"#).unwrap();
        update(&dir, "1", "note", "chữ che mặt").unwrap();
        let saved = fs::read_to_string(dir.join("marks.json")).unwrap();
        assert!(saved.contains("\"la\": true") && saved.contains("chữ che mặt"), "{saved}");
        // video không tồn tại: vẫn lưu đánh dấu, chỉ không có ảnh khung hình
        let id = add(&dir, "exports", "khong-co.mp4", 2.0).unwrap();
        assert_eq!(list(&dir).unwrap().iter().find(|m| m.id == id).unwrap().frame, None);
        assert!(add(&dir, "exports", "../a.mp4", 0.0).is_err());
        remove(&dir, "1").unwrap();
        assert!(dir.join("marks.json").is_file(), "đường dẫn ảnh giả không được xoá file khác");
        assert_eq!(list(&dir).unwrap().len(), 1);
        fs::write(dir.join("marks.json"), "{hong").unwrap();
        assert!(add(&dir, "exports", "a.mp4", 0.0).is_err() && update(&dir, "1", "note", "x").is_err());
        assert_eq!(fs::read_to_string(dir.join("marks.json")).unwrap(), "{hong");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loi_nhac_co_canh_giong_va_khung() {
        let scenes = vec![Scene { name: "Mở đầu".into(), start: 0.0, end: 3.0, text: "xin chào".into() }];
        let m = Mark { id: "1".into(), root: "exports".into(), file: "a.mp4".into(), t: 65.25, note: " ".into(), frame: Some("frames/1.jpg".into()), status: "open".into() };
        let p = marks_prompt("exports", "a.mp4", &[m], &scenes);
        assert!(p.contains("1. 1:05.") && p.contains("[cảnh \"Mở đầu\" 0.0–3.0s, lời: \"xin chào\"] — (không ghi chú") && p.contains(".studio/frames/1.jpg"), "{p}");
        assert_eq!(voice_line("auto"), "");
        assert!(voice_line("Trúc Ly").contains("--voice \"Trúc Ly\""));
        assert!(ratio_line("16:9").contains("width=1920, height=1080") && ratio_line("16:9").contains("-16x9"));
        assert!(ratio_line("9:16").contains("(dọc, 1080×1920)"));
        assert!(scenes_prompt("exports", "a-v2.mp4").contains("exports/a-v2.scenes.json"));
    }
}
