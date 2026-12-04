// Kho kịch bản (`scripts/*.md`): kịch bản mẫu là thư mục có `kich-ban.md`, nội dung đã làm ở `<mẫu>/noi-dung/`.
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone)]
pub struct Info {
    /// đường dẫn tương đối trong `scripts/`
    pub name: String,
    pub title: String,
    pub modified: u64,
    /// kịch bản mẫu (thư mục có kich-ban.md)
    pub template: bool,
    /// số nội dung đã làm từ mẫu
    pub count: usize,
}

fn title_of(path: &Path, fallback: &str) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with('#')).map(|l| l.trim_start_matches('#').trim().to_string()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn modified(path: &Path) -> u64 {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// (tên file, đường dẫn) của các file .md ngay trong thư mục.
fn md_files(dir: &Path) -> Vec<(String, std::path::PathBuf)> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|d| (d.file_name().to_string_lossy().to_string(), d.path())).filter(|(_, p)| p.is_file() && p.extension().is_some_and(|e| e == "md")).collect()
}

fn single(name: String, file: &str, path: &Path) -> Info {
    Info { title: title_of(path, file.trim_end_matches(".md")), name, modified: modified(path), template: false, count: 0 }
}

/// Kịch bản mẫu và kịch bản lẻ, mới sửa đứng trước.
pub fn list(root: &Path) -> Vec<Info> {
    let mut out: Vec<Info> = md_files(root).into_iter().map(|(file, path)| single(file.clone(), &file, &path)).collect();
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let folder = entry.file_name().to_string_lossy().to_string();
        let main = entry.path().join("kich-ban.md");
        if main.is_file() {
            out.push(Info { name: format!("{folder}/kich-ban.md"), title: title_of(&main, &folder), modified: modified(&main), template: true, count: md_files(&entry.path().join("noi-dung")).len() });
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
    out
}

/// Nội dung đã làm từ một kịch bản mẫu.
pub fn videos(root: &Path, template: &str) -> Vec<Info> {
    let Ok(dir) = crate::library::safe_join(root, template) else { return Vec::new() };
    let mut out: Vec<Info> = md_files(&dir.join("noi-dung")).into_iter().map(|(file, path)| single(format!("{template}/noi-dung/{file}"), &file, &path)).collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn read(root: &Path, name: &str) -> Result<String, String> {
    if !name.ends_with(".md") {
        return Err("Chỉ đọc được file .md".into());
    }
    std::fs::read_to_string(crate::library::safe_join(root, name)?).map_err(|x| format!("Không đọc được kịch bản: {x}"))
}

/// Thư mục mẫu chứa kịch bản này; rỗng với kịch bản lẻ.
pub fn folder_of(name: &str) -> &str {
    name.split_once('/').map_or("", |(d, _)| d)
}

/// Markdown tối giản để hiển thị: (loại "h1" | "h2" | "li" | "p", chữ đã bỏ dấu đậm/mã).
pub fn blocks(text: &str) -> Vec<(&'static str, String)> {
    text.lines()
        .filter_map(|raw| {
            let line = raw.trim();
            if line.is_empty() {
                return None;
            }
            let (kind, body) = if let Some(rest) = line.strip_prefix("- ") {
                ("li", rest)
            } else if line.starts_with("##") {
                ("h2", line.trim_start_matches('#'))
            } else if let Some(rest) = line.strip_prefix("# ") {
                ("h1", rest)
            } else {
                ("p", line)
            };
            Some((kind, body.replace("**", "").replace('`', "").trim().to_string()))
        })
        .collect()
}

// ---------- Lời nhắc (giữ nguyên câu chữ của app Tauri) ----------

pub fn new_video_prompt(folder: &str, topic: &str, content: &str) -> String {
    let own = if content.is_empty() {
        String::new()
    } else {
        format!("\n\nNỘI DUNG DO TÔI CHỦ ĐẠO. Đây là nội dung của tôi:\n\"\"\"\n{content}\n\"\"\"\nDùng đúng ý và cách nói của tôi; chỉ sắp xếp vào khung mẫu, rút gọn cho vừa nhịp video. Không tự thêm ý, ví dụ, số liệu hay nguồn mới. Chỗ nào khung cần mà tôi chưa cung cấp thì hỏi lại tôi trước khi viết, đừng tự bịa. LƯU Ý (thay cho bước \"rồi dựng video\" ở trên): tôi muốn duyệt kịch bản trước. Viết và lưu kịch bản xong thì DỪNG, đưa kịch bản cho tôi xem, chưa dựng video cho tới khi tôi đồng ý.")
    };
    format!("Dùng kịch bản mẫu scripts/{folder}/kich-ban.md để làm video mới với chủ đề: \"{topic}\". Đọc kịch bản mẫu và các nội dung đã có trong scripts/{folder}/noi-dung/ (không được trùng chủ đề hay cách nói với các nội dung đó). Viết nội dung mới đúng khung mẫu, lưu thành scripts/{folder}/noi-dung/<ten-khong-dau>.md, rồi dựng video, xuất vào exports/ với tên chưa tồn tại, đúng giọng đọc đã chọn.{own}")
}

pub fn rebuild_prompt(name: &str) -> String {
    let folder = folder_of(name);
    let frame = if folder.is_empty() { String::new() } else { format!(" theo khung trong scripts/{folder}/kich-ban.md") };
    format!("Hãy dựng video từ kịch bản trong scripts/{name}{frame}. Đọc file, giữ nội dung và thứ tự, dựng bản mới trong exports/ với tên chưa tồn tại, đúng giọng đọc đã chọn.")
}

pub fn learn_prompt(rel: &str, name: &str, transcript: &str) -> String {
    let named = if name.is_empty() { String::new() } else { format!(" Đặt tên mẫu: {name}.") };
    let heard = if transcript.is_empty() {
        "Tôi không dán lời thoại; bạn không nghe được âm thanh nên chỉ phân tích hình ảnh, chữ trên màn hình và nhịp cắt, và nói rõ phần nào chưa biết.".to_string()
    } else {
        format!("Lời thoại của clip (tôi dán để bạn hiểu phần nói, chỉ dùng để phân tích cấu trúc):\n{transcript}")
    };
    format!("Tôi thấy clip `library/{rel}` rất hay và muốn làm kịch bản MẪU giống kiểu đó, nhưng nội dung do tôi chủ đạo.{named}\nLàm theo mục \"Học từ clip mẫu\" trong CLAUDE.md: phân tích cấu trúc (nhịp thời gian, các cảnh, hook, bố cục chữ, kiểu chuyển cảnh, cách kể, phần kết), rồi lưu thành kịch bản mẫu ở scripts/<ten-mau>/kich-ban.md, chỗ thuộc về nội dung để thành ô trống [...] cho tôi điền. Không chép lời thoại, chữ, hình hay nhân vật của clip gốc. Chưa dựng video lúc này; xong thì tóm tắt khung và hỏi tôi nội dung muốn đưa vào.\n{heard}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_kho_kich_ban() {
        let dir = std::env::temp_dir().join(format!("vs-slint-scripts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mau/noi-dung")).unwrap();
        std::fs::create_dir_all(dir.join("khong-phai-mau")).unwrap();
        std::fs::write(dir.join("le.md"), "mở đầu\n# Kịch bản lẻ\n").unwrap();
        std::fs::write(dir.join("ghi-chu.txt"), "x").unwrap();
        std::fs::write(dir.join("mau/kich-ban.md"), "## Mẫu N cách nói").unwrap();
        std::fs::write(dir.join("mau/noi-dung/b.md"), "# B").unwrap();
        std::fs::write(dir.join("mau/noi-dung/a.md"), "không có tiêu đề").unwrap();
        let all = list(&dir);
        assert_eq!(all.len(), 2);
        let template = all.iter().find(|i| i.template).unwrap();
        assert_eq!((template.name.as_str(), template.title.as_str(), template.count), ("mau/kich-ban.md", "Mẫu N cách nói", 2));
        assert!(all.iter().any(|i| i.title == "Kịch bản lẻ" && i.name == "le.md"));
        let made = videos(&dir, "mau");
        assert_eq!(made.iter().map(|v| (v.name.as_str(), v.title.as_str())).collect::<Vec<_>>(), [("mau/noi-dung/a.md", "a"), ("mau/noi-dung/b.md", "B")]);
        assert!(videos(&dir, "..").is_empty());
        assert!(read(&dir, "le.md").unwrap().contains("Kịch bản"));
        assert!(read(&dir, "ghi-chu.txt").is_err() && read(&dir, "../x.md").is_err());
        assert_eq!((folder_of("mau/noi-dung/a.md"), folder_of("le.md")), ("mau", ""));
        assert_eq!(blocks("# A\n\n## **B**\n- `c`\n  d\n### E"), [("h1", "A".to_string()), ("h2", "B".into()), ("li", "c".into()), ("p", "d".into()), ("h2", "E".into())]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loi_nhac_kich_ban() {
        let own = new_video_prompt("mau", "giận", "ý của tôi");
        assert!(own.contains("scripts/mau/noi-dung/<ten-khong-dau>.md") && own.contains("ý của tôi") && own.contains("chưa dựng video"));
        assert!(!new_video_prompt("mau", "giận", "").contains("NỘI DUNG DO TÔI"));
        assert!(rebuild_prompt("mau/noi-dung/a.md").contains("theo khung trong scripts/mau/kich-ban.md"));
        assert!(!rebuild_prompt("le.md").contains("theo khung"));
        assert!(learn_prompt("a.mp4", "hoi-dap", "").contains("Đặt tên mẫu: hoi-dap.") && learn_prompt("a.mp4", "", "").contains("không dán lời thoại"));
        assert!(learn_prompt("a.mp4", "", "xin chào").contains("xin chào"));
    }
}
