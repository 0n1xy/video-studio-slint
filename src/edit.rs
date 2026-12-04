// "Sửa chữ" theo cảnh: gọi `work/<dự-án>/studio-edit.cjs` (mỗi mẫu tự khai báo ô sửa được và cách render lại).
use crate::claude::hidden;
use serde_json::{Map, Value};
use std::ffi::OsStr;
use std::path::Path;
use std::process::{Output, Stdio};

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub value: String,
    pub image: bool,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub name: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug)]
pub struct Template {
    /// tên thư mục trong `work/`
    pub project: String,
    pub scenes: Vec<Scene>,
}

fn node(dir: &Path, args: &[&OsStr]) -> Result<Output, String> {
    hidden("node").current_dir(dir).arg("studio-edit.cjs").args(args).stdin(Stdio::null()).output().map_err(|x| format!("Không chạy được node: {x}"))
}

fn last_json(stdout: &[u8]) -> Result<Value, String> {
    let text = String::from_utf8_lossy(stdout);
    let line = text.lines().rev().find(|l| l.trim_start().starts_with('{')).ok_or("Dự án không trả về dữ liệu")?;
    serde_json::from_str(line).map_err(|x| x.to_string())
}

fn parse_scenes(v: &Value) -> Vec<Scene> {
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    v["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| Scene {
            name: text(s, "name"),
            fields: s["fields"].as_array().into_iter().flatten().map(|f| Field { key: text(f, "key"), label: text(f, "label"), value: text(f, "value"), image: f["kind"] == "image" }).filter(|f| !f.key.is_empty()).collect(),
        })
        .collect()
}

/// Tìm mẫu nhận video này. None = video không có mẫu sửa được. Chỉ đọc, không đổi gì.
pub fn fields(project: &Path, video: &Path) -> Result<Option<Template>, String> {
    let stem = video.file_stem().ok_or("Tên file không hợp lệ")?;
    let mut errors = Vec::new();
    for entry in std::fs::read_dir(project.join("work")).into_iter().flatten().flatten() {
        let dir = entry.path();
        if !dir.join("studio-edit.cjs").is_file() {
            continue;
        }
        let out = node(&dir, &["fields".as_ref(), stem])?;
        if out.status.success() {
            return Ok(Some(Template { project: entry.file_name().to_string_lossy().to_string(), scenes: parse_scenes(&last_json(&out.stdout)?) }));
        }
        if out.status.code() != Some(3) {
            errors.push(String::from_utf8_lossy(&out.stderr).trim().to_string()); // mã 3 = không phải video của dự án
        }
    }
    if errors.is_empty() { Ok(None) } else { Err(errors.join("\n")) }
}

/// Ghi thay đổi và render ra video mới (chạy vài phút). Trả về tên file mới.
pub fn apply(project: &Path, template: &str, video: &Path, changes: &[(String, String)]) -> Result<String, String> {
    let stem = video.file_stem().ok_or("Tên file không hợp lệ")?;
    let dir = crate::library::safe_join(&project.join("work"), template)?;
    if !dir.join("studio-edit.cjs").is_file() {
        return Err("Dự án này không hỗ trợ sửa chữ.".into());
    }
    let file = project.join(".studio/edit-changes.json");
    let map: Map<String, Value> = changes.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
    std::fs::create_dir_all(project.join(".studio")).and_then(|()| std::fs::write(&file, Value::Object(map).to_string())).map_err(|x| format!("Không ghi được file thay đổi: {x}"))?;
    let out = node(&dir, &["apply".as_ref(), stem, file.as_os_str()])?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    last_json(&out.stdout)?["video"].as_str().map(str::to_string).ok_or_else(|| "Dự án không trả về tên video mới".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mẫu giả bằng node thật: tìm đúng mẫu (mã 3 = không phải của mẫu), gửi đúng thay đổi, đọc tên bản mới.
    #[test]
    fn goi_mau_sua_chu() {
        let dir = std::env::temp_dir().join(format!("vs-slint-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("work/khac")).unwrap();
        std::fs::create_dir_all(dir.join("work/mau")).unwrap();
        std::fs::write(dir.join("work/khac/studio-edit.cjs"), "process.exit(3)").unwrap();
        std::fs::write(
            dir.join("work/mau/studio-edit.cjs"),
            r#"const [cmd, stem, file] = process.argv.slice(2);
if (stem !== 'bai-hoc') process.exit(3);
if (cmd === 'fields') console.log('dang doc\n' + JSON.stringify({ scenes: [{ name: 'Cảnh 1', fields: [{ key: 'a', label: 'Chữ', value: 'cũ' }, { key: 'h', label: 'Hình', value: 'x', kind: 'image' }] }] }));
else { const c = JSON.parse(require('fs').readFileSync(file, 'utf8')); if (c.a !== 'mới "đây"') { console.error('sai thay đổi'); process.exit(1); } console.log(JSON.stringify({ video: 'bai-hoc-v2.mp4' })); }"#,
        )
        .unwrap();
        let video = dir.join("exports/bai-hoc.mp4");
        let t = fields(&dir, &video).unwrap().unwrap();
        assert_eq!((t.project.as_str(), t.scenes.len()), ("mau", 1));
        assert_eq!(t.scenes[0].fields[1], Field { key: "h".into(), label: "Hình".into(), value: "x".into(), image: true });
        assert!(fields(&dir, &dir.join("exports/la.mp4")).unwrap().is_none());
        assert_eq!(apply(&dir, "mau", &video, &[("a".into(), "mới \"đây\"".into())]).unwrap(), "bai-hoc-v2.mp4");
        assert_eq!(apply(&dir, "mau", &video, &[("a".into(), "khác".into())]).unwrap_err(), "sai thay đổi");
        assert!(apply(&dir, "../mau", &video, &[]).is_err() && apply(&dir, "khong-co", &video, &[]).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
