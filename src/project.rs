// Thư mục dự án: chuẩn bị các file app quản lý, đổi / chuyển dự án, API key kho ảnh, xuất file.
use std::path::{Path, PathBuf};

/// Dòng đầu của CLAUDE.md do app quản lý (cả app cũ lẫn app này).
const RULES_MARK: &str = "<!-- video-studio:rules";

macro_rules! asset {
    ($path:literal) => {
        include_str!(concat!("../assets/", $path))
    };
}

/// (nơi đặt trong dự án, nội dung). App ghi đè khi bản trong app đổi.
const MANAGED: &[(&str, &str)] = &[
    ("CLAUDE.md", asset!("project_claude.md")),
    (".studio/tts/tts.py", asset!("tts.py")),
    (".studio/stt/stt.py", asset!("stt.py")),
    (".studio/img/fetch.py", asset!("img_fetch.py")),
    (".studio/kit/Character.tsx", asset!("kit/Character.tsx")),
    (".studio/kit/Background.tsx", asset!("kit/Background.tsx")),
    (".studio/kit/mouth.ts", asset!("kit/mouth.ts")),
    (".studio/kit/index.ts", asset!("kit/index.ts")),
    (".studio/kit/README.md", asset!("kit/README.md")),
    (".claude/skills/yt-audit/SKILL.md", asset!("skills/yt-audit/SKILL.md")),
    (".claude/skills/yt-chapters/SKILL.md", asset!("skills/yt-chapters/SKILL.md")),
    (".claude/skills/yt-chapters/chapters.py", asset!("skills/yt-chapters/chapters.py")),
    (".claude/skills/yt-comment/SKILL.md", asset!("skills/yt-comment/SKILL.md")),
    (".claude/skills/yt-edit/SKILL.md", asset!("skills/yt-edit/SKILL.md")),
    (".claude/skills/yt-edit/deadair.py", asset!("skills/yt-edit/deadair.py")),
    (".claude/skills/yt-package/SKILL.md", asset!("skills/yt-package/SKILL.md")),
    (".claude/skills/yt-package/title.py", asset!("skills/yt-package/title.py")),
    (".claude/skills/yt-plan/SKILL.md", asset!("skills/yt-plan/SKILL.md")),
    (".claude/skills/yt-retention/SKILL.md", asset!("skills/yt-retention/SKILL.md")),
    (".claude/skills/yt-retention/retention.py", asset!("skills/yt-retention/retention.py")),
    (".claude/skills/yt-script/SKILL.md", asset!("skills/yt-script/SKILL.md")),
    (".claude/skills/yt-script/hooks.json", asset!("skills/yt-script/hooks.json")),
    (".claude/skills/yt-script/hookscore.py", asset!("skills/yt-script/hookscore.py")),
    (".claude/skills/yt-seo/SKILL.md", asset!("skills/yt-seo/SKILL.md")),
    (".claude/skills/yt-shorts/SKILL.md", asset!("skills/yt-shorts/SKILL.md")),
    (".claude/skills/yt-viral/SKILL.md", asset!("skills/yt-viral/SKILL.md")),
    (".claude/skills/yt-viral/swipe.py", asset!("skills/yt-viral/swipe.py")),
    (".claude/skills/LICENSE-youtube-agent-skill.txt", asset!("skills/LICENSE-youtube-agent-skill.txt")),
];

/// File người dùng được sửa: chỉ tạo khi chưa có.
const SEEDS: &[(&str, &str)] = &[
    (".studio/tts/pronounce.json", "{\n  \"_ghi_chu\": \"Từ (trái) sẽ được thay bằng cách viết tiếng Việt (phải) trước khi đọc. Không phân biệt hoa thường. Sửa file này để chỉnh cách đọc.\",\n  \"Antoree\": \"An tô ri\"\n}\n"),
    ("marks.json", "[]"),
];

fn text(x: impl std::fmt::Display) -> String {
    x.to_string()
}

/// Từ chối thư mục đang dùng cho việc khác: app sẽ ghi đè CLAUDE.md của nó.
pub fn check_target(dir: &Path) -> Result<(), String> {
    match std::fs::read(dir.join("CLAUDE.md")) {
        Ok(found) if !String::from_utf8_lossy(&found).trim_start_matches('\u{feff}').starts_with(RULES_MARK) => {
            Err("Thư mục này đã có CLAUDE.md của việc khác. App sẽ ghi đè file đó nên không dùng thư mục này; hãy chọn thư mục khác.".into())
        }
        Err(x) if x.kind() != std::io::ErrorKind::NotFound => Err(format!("Không đọc được CLAUDE.md trong thư mục này: {x}")),
        _ => Ok(()),
    }
}

/// Tạo các thư mục và ghi các file app quản lý (chỉ ghi khi khác nội dung).
pub fn ensure(dir: &Path) -> Result<(), String> {
    check_target(dir)?;
    for sub in ["library", "exports", "work", "scripts", ".studio/frames"] {
        std::fs::create_dir_all(dir.join(sub)).map_err(|x| format!("Không tạo được thư mục {sub}: {x}"))?;
    }
    let write = |rel: &str, content: &str| {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(text)?;
        }
        std::fs::write(path, content).map_err(|x| format!("Không ghi được {rel}: {x}"))
    };
    for (rel, content) in MANAGED {
        if std::fs::read_to_string(dir.join(rel)).map_or(true, |old| old != *content) {
            write(rel, content)?;
        }
    }
    for (rel, content) in SEEDS {
        if !dir.join(rel).exists() {
            write(rel, content)?;
        }
    }
    Ok(())
}

/// Ghi dự án đang dùng vào cấu hình (app cũ đọc cùng file này).
pub fn save_config(config_dir: &Path, project: &Path) -> Result<(), String> {
    std::fs::create_dir_all(config_dir).map_err(text)?;
    let json = serde_json::json!({ "project": project.display().to_string() }).to_string();
    std::fs::write(config_dir.join("config.json"), json).map_err(|x| format!("Không lưu được cấu hình: {x}"))
}

/// API key Pixabay để ở thư mục cấu hình (không nằm trong dự án nên chép/gửi dự án không lộ key);
/// `.studio/img/fetch.py` đọc cùng đường dẫn này. App không bao giờ đọc key để hiện lại.
pub fn pixabay_key_path(config_dir: &Path) -> PathBuf {
    config_dir.join("pixabay.key")
}

pub fn save_pixabay_key(config_dir: &Path, key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() || key.len() > 100 || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Key không đúng dạng (chỉ gồm chữ, số và dấu gạch).".into());
    }
    std::fs::create_dir_all(config_dir).map_err(text)?;
    std::fs::write(pixabay_key_path(config_dir), key).map_err(|x| format!("Không lưu được key: {x}"))
}

#[derive(Debug, Default)]
pub struct Moved {
    pub files: u64,
    pub bytes: u64,
    pub skipped: Vec<String>,
}

/// Chép cả cây thư mục, bỏ `node_modules` (cài lại được) và hai môi trường Python
/// (chứa đường dẫn tuyệt đối nên chép sang chỗ khác sẽ hỏng; script tự tạo lại).
fn copy_tree(src: &Path, dst: &Path, rel: &Path, out: &mut Moved) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(text)?;
    for entry in std::fs::read_dir(src).map_err(text)? {
        let entry = entry.map_err(text)?;
        let name = entry.file_name();
        let kind = entry.file_type().map_err(text)?;
        let inner = rel.join(&name);
        if name == "node_modules" || (name == "venv" && (rel == Path::new(".studio/tts") || rel == Path::new(".studio/stt"))) {
            out.skipped.push(inner.to_string_lossy().replace('\\', "/"));
        } else if kind.is_dir() {
            copy_tree(&entry.path(), &dst.join(&name), &inner, out)?;
        } else if kind.is_file() {
            out.bytes += std::fs::copy(entry.path(), dst.join(&name)).map_err(|x| format!("Không chép được {}: {x}", inner.display()))?;
            out.files += 1;
        }
    }
    Ok(())
}

/// Chép dữ liệu dự án sang thư mục mới còn trống. Không xoá gì ở thư mục cũ và chưa đổi dự án.
pub fn move_data(src: &Path, dst: &Path) -> Result<Moved, String> {
    if !dst.is_absolute() {
        return Err("Đường dẫn thư mục mới không hợp lệ.".into());
    }
    // kiểm tra vị trí TRƯỚC khi tạo, để chọn nhầm thì không để lại thư mục rỗng trong dự án
    let from = std::fs::canonicalize(src).map_err(text)?;
    let real = dst.ancestors().find_map(|a| std::fs::canonicalize(a).ok().map(|c| c.join(dst.strip_prefix(a).unwrap_or(Path::new(""))))).ok_or("Đường dẫn thư mục mới không hợp lệ.")?;
    if real.starts_with(&from) || from.starts_with(&real) {
        return Err("Thư mục mới không được trùng, nằm trong hoặc chứa thư mục dự án hiện tại.".into());
    }
    std::fs::create_dir_all(dst).map_err(text)?;
    let to = std::fs::canonicalize(dst).map_err(text)?;
    if std::fs::read_dir(&to).map_err(text)?.next().is_some() {
        return Err("Thư mục mới phải còn trống để tránh trộn lẫn hai bộ dữ liệu.".into());
    }
    let mut out = Moved::default();
    copy_tree(&from, &to, Path::new(""), &mut out)?;
    Ok(out)
}

/// "Xuất file": chép một video/âm thanh ra chỗ người dùng chọn.
pub fn export_copy(src: &Path, dest: &Path) -> Result<(), String> {
    if !dest.is_absolute() {
        return Err("Đường dẫn đích không hợp lệ.".into());
    }
    // so đường dẫn thật: Windows không phân biệt hoa thường, chép một file đè lên chính nó sẽ làm rỗng file
    let same = matches!((std::fs::canonicalize(src), std::fs::canonicalize(dest)), (Ok(a), Ok(b)) if a == b);
    if same {
        return Err("Đích trùng với file gốc, hãy chọn nơi khác hoặc đặt tên khác.".into());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(text)?;
    }
    std::fs::copy(src, dest).map(|_| ()).map_err(|x| format!("Không xuất được file: {x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vs-slint-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(dir: &Path, rel: &str, content: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    #[test]
    fn chuan_bi_du_an_va_tu_choi_thu_muc_cua_viec_khac() {
        let dir = temp("ensure");
        ensure(&dir).unwrap();
        for (rel, _) in MANAGED.iter().chain(SEEDS) {
            assert!(dir.join(rel).is_file(), "thiếu {rel}");
        }
        // file app quản lý thì ghi lại, file người dùng được sửa thì giữ nguyên
        put(&dir, ".studio/tts/tts.py", "cu");
        put(&dir, "marks.json", "[1]");
        put(&dir, "CLAUDE.md", "<!-- video-studio:rules v1 -->\ncu");
        ensure(&dir).unwrap();
        assert!(std::fs::read_to_string(dir.join(".studio/tts/tts.py")).unwrap().len() > 100);
        let rules = std::fs::read_to_string(dir.join("CLAUDE.md")).unwrap();
        assert!(rules.len() > 500);
        assert!(rules.starts_with("<!-- video-studio:rules v18"), "đổi quy tắc thì phải tăng phiên bản");
        for must in ["lemo-opuscar", "Chỉ dùng khi người dùng nói tên một phong cách", "work/<ten>/", "CC-BY-NC-4.0", "KHÔNG hỏi lại"] {
            assert!(rules.contains(must), "quy tắc Lemo-Opuscar thiếu: {must}");
        }
        assert_eq!(std::fs::read_to_string(dir.join("marks.json")).unwrap(), "[1]");
        let other = temp("ensure-khac");
        put(&other, "CLAUDE.md", "# quy tắc của dự án khác");
        assert!(ensure(&other).is_err());
        assert_eq!(std::fs::read_to_string(other.join("CLAUDE.md")).unwrap(), "# quy tắc của dự án khác");
        assert!(!other.join("library").exists(), "bị từ chối thì không được tạo gì");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn chuyen_du_lieu_bo_venv_node_modules_va_xuat_file() {
        let base = temp("move");
        let (src, dst) = (base.join("src"), base.join("dst"));
        for f in ["library/a.mp4", "exports/b.mp4", "scripts/t/kich-ban.md", ".studio/tts/voices/v.wav", ".studio/tts/venv/Scripts/python.exe", ".studio/stt/venv/Scripts/python.exe", "work/x/node_modules/p/i.js", "work/x/src/a.tsx", "work/y/venv/giu.txt", "marks.json"] {
            put(&src, f, "data");
        }
        assert!(move_data(&src, &src.join("con")).is_err(), "không chuyển vào bên trong");
        assert!(!src.join("con").exists(), "bị từ chối thì không được tạo gì");
        assert!(move_data(&src, &base).is_err(), "không chuyển ra thư mục chứa dự án");
        let moved = move_data(&src, &dst).unwrap();
        for f in ["library/a.mp4", "exports/b.mp4", "scripts/t/kich-ban.md", ".studio/tts/voices/v.wav", "work/x/src/a.tsx", "work/y/venv/giu.txt", "marks.json"] {
            assert!(dst.join(f).exists(), "thiếu {f}");
        }
        assert!(!dst.join(".studio/tts/venv").exists() && !dst.join(".studio/stt/venv").exists() && !dst.join("work/x/node_modules").exists());
        assert_eq!((moved.files, moved.skipped.len()), (7, 3));
        assert!(src.join(".studio/tts/venv/Scripts/python.exe").exists(), "thư mục cũ phải còn nguyên");
        assert!(move_data(&src, &dst).is_err(), "đích phải trống");

        let video = src.join("exports/b.mp4");
        export_copy(&video, &base.join("ra/moi.mp4")).unwrap();
        assert_eq!(std::fs::read_to_string(base.join("ra/moi.mp4")).unwrap(), "data");
        assert!(export_copy(&video, &src.join("exports/B.MP4")).is_err());
        assert_eq!(std::fs::read_to_string(&video).unwrap(), "data");
        assert!(export_copy(&video, Path::new("tuong-doi.mp4")).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cau_hinh_va_key_kho_anh() {
        let dir = temp("config");
        let chosen = dir.join("du an");
        std::fs::create_dir_all(&chosen).unwrap();
        save_config(&dir, &chosen).unwrap();
        let saved = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert_eq!(crate::library::project_from_config(&saved, PathBuf::from("khac")), chosen);
        assert!(save_pixabay_key(&dir, "  ").is_err() && save_pixabay_key(&dir, "co khoang trang").is_err() && save_pixabay_key(&dir, &"a".repeat(101)).is_err());
        assert!(!pixabay_key_path(&dir).exists());
        save_pixabay_key(&dir, " abc-123 ").unwrap();
        assert_eq!(std::fs::read_to_string(pixabay_key_path(&dir)).unwrap(), "abc-123");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
