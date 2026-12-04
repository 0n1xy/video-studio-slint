// Thư viện và "Bản đã dựng": chỉ thao tác file, không dính giao diện. Hành vi giữ như app Tauri cũ.
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

pub type R<T> = Result<T, String>;
fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub rel: String,
    pub name: String,
    pub is_dir: bool,
    pub kind: &'static str,
    pub size: u64,
    pub modified: u64,
    pub path: PathBuf,
}

/// Dự án đang dùng của app cũ (chỉ ĐỌC file cấu hình); chưa có thì dùng `fallback`.
pub fn project_from_config(config: &str, fallback: PathBuf) -> PathBuf {
    serde_json::from_str::<serde_json::Value>(config).ok().and_then(|v| v["project"].as_str().map(PathBuf::from)).filter(|p| p.is_dir()).unwrap_or(fallback)
}

pub fn safe_join(base: &Path, rel: &str) -> R<PathBuf> {
    let mut out = base.to_path_buf();
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return Err(format!("Đường dẫn không hợp lệ: {rel}")),
        }
    }
    Ok(out)
}

pub fn kind_of(p: &Path) -> &'static str {
    match p.extension().and_then(|s| s.to_str()).map(str::to_lowercase).as_deref() {
        Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg") => "image",
        Some("mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v") => "video",
        Some("mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac") => "audio",
        _ => "other",
    }
}

fn entry(path: PathBuf, rel: String, name: String, md: &fs::Metadata) -> Entry {
    let is_dir = md.is_dir();
    Entry {
        rel,
        name,
        is_dir,
        kind: if is_dir { "folder" } else { kind_of(&path) },
        size: if is_dir { 0 } else { md.len() },
        modified: md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0),
        path,
    }
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<Entry>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut items: Vec<_> = rd.filter_map(Result::ok).filter(|d| !d.file_name().to_string_lossy().starts_with('.')).collect();
    items.sort_by_key(|d| (!d.path().is_dir(), d.file_name().to_string_lossy().to_lowercase()));
    for d in items {
        if out.len() >= 8000 {
            return;
        }
        let name = d.file_name().to_string_lossy().to_string();
        let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let Ok(md) = d.metadata() else { continue };
        out.push(entry(d.path(), child.clone(), name, &md));
        if md.is_dir() {
            walk(&d.path(), &child, out);
        }
    }
}

pub fn list_library(base: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    walk(base, "", &mut out);
    out
}

pub fn list_exports(base: &Path) -> Vec<Entry> {
    let mut out: Vec<Entry> = fs::read_dir(base)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|d| d.path().is_file() && kind_of(&d.path()) == "video")
        .filter_map(|d| {
            let name = d.file_name().to_string_lossy().to_string();
            Some(entry(d.path(), name.clone(), name, &d.metadata().ok()?))
        })
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
    out
}

pub fn parent_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(p, _)| p)
}

pub struct Row {
    pub index: usize,
    pub depth: i32,
    pub children: usize,
}

/// Dòng nhìn thấy trong cây. Đang tìm hoặc lọc theo loại thì trả danh sách phẳng chỉ gồm file.
pub fn visible_rows(entries: &[Entry], open: &BTreeSet<String>, filter: &str, kind: &str) -> Vec<Row> {
    let needle = filter.trim().to_lowercase();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for x in entries {
        *count.entry(parent_of(&x.rel)).or_default() += 1;
    }
    let row = |index: usize, depth: i32| Row { index, depth, children: count.get(entries[index].rel.as_str()).copied().unwrap_or(0) };
    if !needle.is_empty() || kind != "all" {
        return entries.iter().enumerate().filter(|(_, x)| !x.is_dir && (kind == "all" || x.kind == kind) && x.name.to_lowercase().contains(&needle)).map(|(i, _)| row(i, 0)).collect();
    }
    // entries đã theo thứ tự duyệt cây: hiện một mục khi mọi thư mục cha của nó đang mở
    entries
        .iter()
        .enumerate()
        .filter(|(_, x)| {
            let mut p = parent_of(&x.rel);
            while !p.is_empty() {
                if !open.contains(p) {
                    return false;
                }
                p = parent_of(p);
            }
            true
        })
        .map(|(i, x)| row(i, x.rel.matches('/').count() as i32))
        .collect()
}

pub struct Version {
    pub n: u32,
    pub index: usize,
}
pub struct Group {
    pub base: String,
    pub versions: Vec<Version>,
}

/// Gộp `ten.mp4`, `ten-v2.mp4`… thành một thẻ; thẻ có bản mới nhất đứng trước.
pub fn export_groups(list: &[Entry]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (index, x) in list.iter().enumerate() {
        let stem = x.name.rsplit_once('.').map_or(x.name.as_str(), |(s, _)| s);
        let (base, n) = stem.rsplit_once("-v").and_then(|(b, v)| Some((b, v.parse().ok()?))).unwrap_or((stem, 1));
        match groups.iter_mut().find(|g| g.base == base) {
            Some(g) => g.versions.push(Version { n, index }),
            None => groups.push(Group { base: base.to_string(), versions: vec![Version { n, index }] }),
        }
    }
    for g in &mut groups {
        g.versions.sort_by_key(|v| (v.n, list[v.index].modified));
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.versions.iter().map(|v| list[v.index].modified).max()));
    groups
}

fn unique(dir: &Path, name: &std::ffi::OsStr) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    (2..).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|c| !c.exists()).unwrap()
}

fn copy_any(src: &Path, dst: &Path) -> R<u32> {
    if !src.is_dir() {
        fs::copy(src, dst).map_err(e)?;
        return Ok(1);
    }
    if dst.starts_with(src) {
        return Err("Không thể chép một thư mục vào chính nó.".into());
    }
    fs::create_dir_all(dst).map_err(e)?;
    let mut n = 0;
    for ent in fs::read_dir(src).map_err(e)? {
        let ent = ent.map_err(e)?;
        n += copy_any(&ent.path(), &dst.join(ent.file_name()))?;
    }
    Ok(n)
}

/// Nhập file hoặc cả thư mục vào `library/<dest>`; trùng tên thì thêm " (2)".
pub fn import(library: &Path, paths: &[PathBuf], dest: &str) -> R<u32> {
    let target = safe_join(library, dest)?;
    fs::create_dir_all(&target).map_err(e)?;
    let mut n = 0;
    for src in paths {
        let Some(name) = src.file_name() else { continue };
        // chặn trước khi tạo gì: chép thư mục chứa đích vào đích sẽ lặp vô hạn
        if src.is_dir() && target.starts_with(src) {
            return Err("Không thể chép một thư mục vào chính nó.".into());
        }
        n += copy_any(src, &unique(&target, name))?;
    }
    Ok(n)
}

fn valid_name(name: &str) -> R<&str> {
    let n = name.trim();
    if n.is_empty() || n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) || n == "." || n == ".." {
        return Err("Tên không hợp lệ.".into());
    }
    Ok(n)
}

pub fn make_folder(library: &Path, parent: &str, name: &str) -> R<()> {
    let dir = safe_join(library, parent)?.join(valid_name(name)?);
    if dir.exists() {
        return Err("Đã có thư mục cùng tên.".into());
    }
    fs::create_dir_all(dir).map_err(e)
}

pub fn rename(root: &Path, rel: &str, new_name: &str) -> R<()> {
    let from = safe_join(root, rel)?;
    let to = from.with_file_name(valid_name(new_name)?);
    if from == root || to.exists() {
        return Err("Đã có mục cùng tên.".into());
    }
    fs::rename(from, to).map_err(e)
}

pub fn move_to(library: &Path, rel: &str, dest_dir: &str) -> R<()> {
    let from = safe_join(library, rel)?;
    let dir = safe_join(library, dest_dir)?;
    if from == library || dir.starts_with(&from) {
        return Err("Không thể chuyển một thư mục vào chính nó.".into());
    }
    let Some(name) = from.file_name() else { return Err("Thiếu tên.".into()) };
    fs::rename(&from, unique(&dir, name)).map_err(e)
}

pub fn scenes_sidecar(video: &Path) -> Option<PathBuf> {
    let stem = video.file_stem()?.to_string_lossy().to_string();
    Some(video.with_file_name(format!("{stem}.scenes.json")))
}

fn delete_with_sidecar(p: &Path, del: impl Fn(&Path) -> R<()>) -> R<()> {
    let sides: Vec<PathBuf> = if p.is_file() && kind_of(p) == "video" {
        scenes_sidecar(p).into_iter().chain([p.with_extension("sounds.json")]).filter(|s| s.is_file()).collect()
    } else {
        Vec::new()
    };
    del(p)?;
    for s in sides {
        let _ = del(&s); // video đã xoá xong; file đi kèm lỗi thì bỏ qua
    }
    Ok(())
}

/// Xoá vào Thùng rác của Windows nên khôi phục được. Không bao giờ xoá chính thư mục gốc.
pub fn delete(root: &Path, rel: &str) -> R<()> {
    let p = safe_join(root, rel)?;
    if p == root {
        return Err("Không thể xoá thư mục gốc.".into());
    }
    delete_with_sidecar(&p, |x| trash::delete(x).map_err(e))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub fn parse_scenes(json: &str) -> Vec<Scene> {
    let v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).unwrap_or_default();
    let mut out: Vec<Scene> = v["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let (start, end) = (s["start"].as_f64()?, s["end"].as_f64()?);
            let name = s["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Cảnh").to_string();
            (start >= 0.0 && end > start).then(|| Scene { name, start, end, text: s["text"].as_str().unwrap_or("").trim().to_string() })
        })
        .collect();
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

pub fn load_scenes(video: &Path) -> Vec<Scene> {
    scenes_sidecar(video).and_then(|p| fs::read_to_string(p).ok()).map(|s| parse_scenes(&s)).unwrap_or_default()
}

pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b > 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b > 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else {
        format!("{} KB", ((b / 1e3).round() as u64).max(1))
    }
}

pub fn ago_text(now: u64, then: u64) -> String {
    let d = now.saturating_sub(then);
    match d {
        0..90 => "vừa xong".into(),
        90..3600 => format!("{} phút trước", (d + 30) / 60),
        3600..86400 => format!("{} giờ trước", (d + 1800) / 3600),
        _ => format!("{} ngày trước", (d + 43200) / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vs-lib-{tag}-{}", std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn chan_duong_dan_thoat_ra_ngoai() {
        let base = Path::new("C:/a");
        for bad in ["../x", "x/../../y", "C:/windows", "/etc"] {
            assert!(safe_join(base, bad).is_err(), "{bad}");
        }
        assert_eq!(safe_join(base, "b/c.mp4").unwrap(), base.join("b").join("c.mp4"));
        assert!(delete(base, "").is_err(), "không được xoá thư mục gốc");
        assert!(rename(base, "", "x").is_err() && move_to(base, "", "b").is_err());
    }

    #[test]
    fn nhap_doi_ten_chuyen_va_cay() {
        let root = temp("tree");
        let (lib, outside) = (root.join("library"), root.join("ngoai"));
        fs::create_dir_all(outside.join("bo/sau")).unwrap();
        fs::write(outside.join("bo/sau/anh.PNG"), "1").unwrap();
        fs::write(outside.join("nhac.mp3"), "2").unwrap();
        fs::create_dir_all(&lib).unwrap();
        assert_eq!(import(&lib, &[outside.join("bo"), outside.join("nhac.mp3")], "").unwrap(), 2);
        assert_eq!(import(&lib, &[outside.join("nhac.mp3")], "").unwrap(), 1);
        assert!(lib.join("nhac (2).mp3").exists(), "trùng tên phải thêm số");
        assert!(import(&lib, &[lib.clone()], "bo").is_err(), "không chép vào chính nó");

        let all = list_library(&lib);
        let names = |rows: &[Row]| rows.iter().map(|r| all[r.index].rel.clone()).collect::<Vec<_>>();
        let mut open = BTreeSet::new();
        assert_eq!(names(&visible_rows(&all, &open, "", "all")), ["bo", "nhac (2).mp3", "nhac.mp3"]);
        open.insert("bo/sau".into()); // cha chưa mở thì con vẫn ẩn
        assert_eq!(visible_rows(&all, &open, "", "all").len(), 3);
        open.insert("bo".into());
        let rows = visible_rows(&all, &open, "", "all");
        assert_eq!(names(&rows), ["bo", "bo/sau", "bo/sau/anh.PNG", "nhac (2).mp3", "nhac.mp3"]);
        assert_eq!((rows[2].depth, rows[0].children), (2, 1));
        assert_eq!(names(&visible_rows(&all, &open, "ANH", "all")), ["bo/sau/anh.PNG"]);
        assert_eq!(visible_rows(&all, &open, "", "audio").len(), 2);

        make_folder(&lib, "", "moi").unwrap();
        assert!(make_folder(&lib, "", "moi").is_err() && make_folder(&lib, "", "a/b").is_err());
        rename(&lib, "nhac.mp3", "bai.mp3").unwrap();
        assert!(rename(&lib, "bai.mp3", "nhac (2).mp3").is_err(), "không ghi đè");
        move_to(&lib, "bai.mp3", "moi").unwrap();
        assert!(lib.join("moi/bai.mp3").exists());
        assert!(move_to(&lib, "bo", "bo/sau").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn gop_phien_ban_va_xoa_kem_file_canh() {
        let d = temp("exports");
        for n in ["a.mp4", "a-v2.mp4", "a-v10.mp4", "b-vui.mp4", "a.scenes.json", "ghi-chu.srt"] {
            fs::write(d.join(n), "x").unwrap();
        }
        let list = list_exports(&d);
        assert_eq!(list.len(), 4);
        let groups = export_groups(&list);
        let a = groups.iter().find(|g| g.base == "a").unwrap();
        assert_eq!(a.versions.iter().map(|v| v.n).collect::<Vec<_>>(), [1, 2, 10]);
        assert!(groups.iter().any(|g| g.base == "b-vui"), "-vui không phải số phiên bản");
        delete_with_sidecar(&d.join("a.mp4"), |p| fs::remove_file(p).map_err(e)).unwrap();
        assert!(!d.join("a.scenes.json").exists() && d.join("a-v2.mp4").exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn doc_canh_va_chu_hien_thi() {
        let s = parse_scenes("\u{feff}{\"scenes\":[{\"start\":3,\"end\":5},{\"name\":\"Hook\",\"start\":0,\"end\":3},{\"start\":9,\"end\":8}]}");
        assert_eq!(s.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Hook", "Cảnh"]);
        assert!(parse_scenes("hỏng").is_empty());
        assert_eq!(size_text(1_500_000), "1.5 MB");
        assert_eq!(ago_text(1000, 950), "vừa xong");
        assert_eq!(ago_text(10_000, 2_800), "2 giờ trước");
    }
}
