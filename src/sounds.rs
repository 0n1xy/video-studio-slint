// Tab "Âm thanh": xem từng âm thanh của một bản đã dựng, bỏ bớt rồi xuất bản mới (giữ nguyên hình).
// Danh sách nằm ở exports/<video>.sounds.json do Claude ghi lúc dựng.
use crate::claude::hidden;
use crate::{App, Background, Side, SoundRow, State};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Clip {
    /// "voice" | "music" | "fx"
    pub r#type: String,
    pub name: String,
    /// tính từ gốc dự án
    pub file: String,
    pub at: f64,
    pub volume: Option<f64>,
}

#[derive(Serialize, Deserialize, Default)]
struct Manifest {
    clips: Vec<Clip>,
}

fn sidecar(video: &Path, kind: &str) -> PathBuf {
    video.with_extension(format!("{kind}.json"))
}

pub fn load(video: &Path) -> Vec<Clip> {
    let text = std::fs::read_to_string(sidecar(video, "sounds")).unwrap_or_default();
    serde_json::from_str::<Manifest>(text.trim_start_matches('\u{feff}')).unwrap_or_default().clips
}

/// "ten-v2" -> "ten-v3", không bao giờ trùng file đang có.
fn next_version(video: &Path) -> PathBuf {
    let stem = video.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let base = match stem.rsplit_once("-v") {
        Some((b, n)) if n.parse::<u32>().is_ok() => b.to_string(),
        _ => stem,
    };
    (2..).map(|n| video.with_file_name(format!("{base}-v{n}.mp4"))).find(|p| !p.exists()).expect("dãy tên vô hạn")
}

/// Trộn các âm thanh còn giữ, ghép vào hình cũ (không dựng lại), kèm file cảnh và danh sách mới.
pub fn export(project: &Path, video: &Path, keep: &[Clip], seconds: f64) -> Result<String, String> {
    if keep.is_empty() {
        return Err("Phải giữ lại ít nhất một âm thanh.".into());
    }
    let mut command = hidden("ffmpeg");
    command.args(["-v", "error", "-n", "-i"]).arg(video);
    let mut filter = String::new();
    for (i, c) in keep.iter().enumerate() {
        let path = crate::library::safe_join(project, &c.file)?;
        if !path.is_file() {
            return Err(format!("Không còn file âm thanh: {}", c.file));
        }
        command.arg("-i").arg(path);
        let at = if c.at.is_finite() { c.at.max(0.0) } else { 0.0 };
        let volume = c.volume.filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 8.0);
        // pan: clip mono ra hai loa mà không bị nhỏ đi 3 dB
        filter += &format!("[{}:a]aresample=48000,pan=stereo|FL=FL+FC|FR=FR+FC,volume={volume},adelay={}:all=1[a{i}];", i + 1, (at * 1000.0).round() as u64);
    }
    filter += &(0..keep.len()).map(|i| format!("[a{i}]")).collect::<String>();
    filter += &format!("amix=inputs={}:normalize=0:dropout_transition=0,alimiter=limit=0.95:level=false,apad[a]", keep.len());
    let dest = next_version(video);
    let out = command
        .args(["-filter_complex", &filter, "-map", "0:v", "-map", "[a]", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-t", &format!("{seconds:.3}")])
        .arg(&dest)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|x| format!("Không chạy được ffmpeg: {x}"))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&dest); // -n: đích chắc chắn do lần này tạo ra
        return Err(format!("Xuất thất bại: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")));
    }
    let _ = std::fs::copy(sidecar(video, "scenes"), sidecar(&dest, "scenes")); // video cũ có thể không có file cảnh
    let list = serde_json::to_string_pretty(&Manifest { clips: keep.to_vec() }).map_err(|x| x.to_string())?;
    std::fs::write(sidecar(&dest, "sounds"), list).map_err(|x| x.to_string())?;
    Ok(dest.file_name().unwrap_or_default().to_string_lossy().to_string())
}

pub fn list_prompt(rel: &str) -> String {
    let stem = rel.rsplit_once('.').map_or(rel, |(s, _)| s);
    format!("Hãy lập danh sách âm thanh cho video `exports/{rel}` theo mục \"Danh sách âm thanh\" trong CLAUDE.md: tìm dự án đã dựng nó trong work/, tách riêng từng lời đọc, từng hiệu ứng và nhạc nền thành file wav trong work/<ten>/sounds/{stem}/ (mức âm lượng đúng như đang nghe trong video), rồi ghi `exports/{stem}.sounds.json`. KHÔNG dựng lại video và không đụng file đã có trong exports/.")
}

fn label(kind: &str) -> &'static str {
    match kind {
        "voice" => "Giọng",
        "music" => "Nhạc",
        "fx" => "Hiệu ứng",
        _ => "Khác",
    }
}

/// Xếp hàng cho từng clip (đã sắp theo `at`): mỗi loại một nhóm, hai tiếng đè nhau thì sang hàng khác.
fn lanes(clips: &[(&str, f64, f64)]) -> (Vec<usize>, Vec<String>) {
    let order = |k: &str| ["voice", "music", "fx"].iter().position(|x| *x == k).unwrap_or(3);
    let mut rows = vec![0; clips.len()];
    let mut names = Vec::new();
    for group in 0..4 {
        let mut ends: Vec<f64> = Vec::new();
        let base = names.len();
        for (i, (kind, at, dur)) in clips.iter().enumerate().filter(|(_, c)| order(c.0) == group) {
            let k = ends.iter().position(|end| *end <= at + 0.05).unwrap_or_else(|| {
                ends.push(0.0);
                names.push(if ends.len() == 1 { label(kind).to_string() } else { format!("{} {}", label(kind), ends.len()) });
                ends.len() - 1
            });
            ends[k] = at + dur;
            rows[i] = base + k;
        }
    }
    (rows, names)
}

pub type Wave = (f64, SharedPixelBuffer<Rgba8Pixel>);

/// Độ dài (giây) và hình sóng của một file tiếng; file hỏng thì trả về rỗng.
fn wave(path: &Path) -> Wave {
    const RATE: usize = 4000;
    let raw = hidden("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-ac", "1", "-ar", "4000", "-f", "s16le", "-"]).stdin(std::process::Stdio::null()).output().map(|o| o.stdout).unwrap_or_default();
    let samples: Vec<u16> = raw.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).collect();
    let (width, height) = ((samples.len() / 40).clamp(1, 800), 26);
    let mut image = SharedPixelBuffer::<Rgba8Pixel>::new(width as u32, height as u32);
    let pixels = image.make_mut_slice();
    for x in 0..width {
        let part = &samples[x * samples.len() / width..(x + 1) * samples.len() / width];
        let half = part.iter().max().map_or(0, |p| *p as usize * (height / 2) / 32768);
        for y in height / 2 - half..height / 2 + half {
            pixels[y * width + x] = Rgba8Pixel { r: 255, g: 255, b: 255, a: 90 };
        }
    }
    (samples.len() as f64 / RATE as f64, image)
}

impl State {
    fn current_export(&self) -> Option<PathBuf> {
        self.selected.as_ref().filter(|s| s.root == "exports").map(|s| self.project.join(s.root).join(&s.rel))
    }

    pub fn load_sounds(&mut self, app: &App) {
        self.side.sounds = self.current_export().map(|v| load(&v)).unwrap_or_default();
        self.side.sounds.sort_by(|a, b| a.at.total_cmp(&b.at));
        self.side.removed.clear();
        self.side.waves.clear();
        app.global::<Side>().set_sound_selected(-1);
        self.render_sounds(app);
        let Some(video) = self.current_export().filter(|_| !self.side.sounds.is_empty()) else { return };
        let paths: Vec<_> = self.side.sounds.iter().map(|c| crate::library::safe_join(&self.project, &c.file).ok()).collect();
        let tx = self.background.0.clone();
        std::thread::spawn(move || {
            let waves = paths.iter().map(|p| p.as_deref().map_or_else(|| wave(Path::new("")), wave)).collect();
            let _ = tx.send(Background::Waves(video, waves));
        });
    }

    pub fn got_waves(&mut self, app: &App, video: PathBuf, waves: Vec<Wave>) {
        if self.current_export() == Some(video) && waves.len() == self.side.sounds.len() {
            self.side.waves = waves.into_iter().map(|(dur, image)| (dur, slint::Image::from_rgba8(image))).collect();
            self.render_sounds(app);
        }
    }

    fn render_sounds(&self, app: &App) {
        let dur = |i: usize| self.side.waves.get(i).map_or(0.0, |w| w.0).max(0.3);
        let shape: Vec<(&str, f64, f64)> = self.side.sounds.iter().enumerate().map(|(i, c)| (c.r#type.as_str(), c.at, dur(i))).collect();
        let (lane, tracks) = lanes(&shape);
        let rows: Vec<SoundRow> = self
            .side
            .sounds
            .iter()
            .enumerate()
            .map(|(i, c)| SoundRow {
                kind: c.r#type.as_str().into(),
                label: label(&c.r#type).into(),
                name: if c.name.is_empty() { c.file.as_str().into() } else { c.name.as_str().into() },
                time: format!("{}:{:04.1}", (c.at / 60.0) as u32, c.at % 60.0).into(),
                removed: self.side.removed.contains(&i),
                at: c.at as f32,
                dur: dur(i) as f32,
                row: lane[i] as i32,
                wave: self.side.waves.get(i).map(|w| w.1.clone()).unwrap_or_default(),
            })
            .collect();
        let side = app.global::<Side>();
        side.set_sounds(ModelRc::new(VecModel::from(rows)));
        side.set_sound_tracks(ModelRc::new(VecModel::from(tracks.into_iter().map(Into::into).collect::<Vec<slint::SharedString>>())));
        side.set_sounds_removed(self.side.removed.len() as i32);
        let empty = match self.current_export() {
            None => "Chọn một bản đã dựng để xem các âm thanh trong đó.",
            Some(_) if self.side.sounds.is_empty() => "Video này chưa có danh sách âm thanh (tiếng đã trộn thành một track).",
            Some(_) => "",
        };
        side.set_sounds_empty(empty.into());
        side.set_sounds_can_ask(self.current_export().is_some() && self.side.sounds.is_empty());
    }

    pub fn sound_toggle(&mut self, app: &App, index: i32) {
        let i = index as usize;
        if !self.side.removed.remove(&i) {
            self.side.removed.insert(i);
        }
        self.render_sounds(app);
    }

    pub fn sound_play(&mut self, app: &App, index: i32) {
        let Some(c) = self.side.sounds.get(index as usize) else { return };
        match crate::library::safe_join(&self.project, &c.file) {
            Ok(path) if path.is_file() => self.play_sample(app, &path),
            _ => self.toast(app, "Không còn file âm thanh này.", true),
        }
    }

    pub fn sound_seek(&mut self, app: &App, index: i32) {
        let Some(at) = self.side.sounds.get(index as usize).map(|c| c.at) else { return };
        self.side.preview = None; // bấm vào dòng cũng là cách dừng nghe riêng
        if let Some(e) = self.engine.as_mut() {
            e.stop_segments();
            let result = e.set_playing(false).and_then(|()| e.seek(at + 0.001));
            if let Err(x) = result {
                self.toast(app, x, true);
            }
        }
    }

    pub fn sounds_export(&mut self, app: &App) {
        let (Some(video), Some(seconds)) = (self.current_export(), self.engine.as_ref().map(|e| e.info.duration)) else { return };
        if self.side.run.is_some() {
            return self.toast(app, "Claude đang làm việc: chờ xong rồi mới xuất.", true);
        }
        let keep: Vec<Clip> = self.side.sounds.iter().enumerate().filter(|(i, _)| !self.side.removed.contains(i)).map(|(_, c)| c.clone()).collect();
        self.toast(app, "Đang xuất bản mới…", false);
        let (project, tx) = (self.project.clone(), self.background.0.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Background::Remixed(export(&project, &video, &keep, seconds)));
        });
    }

    pub fn sounds_ask(&mut self, app: &App) {
        let Some(sel) = self.selected.clone().filter(|s| s.root == "exports") else { return };
        if self.ask_claude(app, list_prompt(&sel.rel), format!("Lập danh sách âm thanh cho {}", sel.rel)) {
            app.global::<Side>().set_tab("chat".into());
        }
    }

    pub fn remixed(&mut self, app: &App, result: Result<String, String>) {
        match result {
            Ok(rel) => {
                self.load(app);
                self.select(app, Some(crate::Selection { root: "exports", rel: rel.clone() }));
                self.render(app);
                self.toast(app, format!("Đã xuất {rel}. Bản cũ vẫn giữ nguyên."), false);
            }
            Err(x) => self.toast(app, x, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_a_clip_writes_a_new_version_and_keeps_the_old_one() {
        let dir = std::env::temp_dir().join(format!("vs-sounds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("exports")).unwrap();
        let ffmpeg = |args: &[&str]| assert!(hidden("ffmpeg").current_dir(&dir).args(["-v", "error"]).args(args).status().unwrap().success());
        ffmpeg(&["-f", "lavfi", "-i", "color=s=64x64:d=2", "-pix_fmt", "yuv420p", "exports/a.mp4"]);
        ffmpeg(&["-f", "lavfi", "-i", "sine=duration=1", "mono.wav"]);
        ffmpeg(&["-f", "lavfi", "-i", "sine=duration=1", "-ac", "2", "stereo.wav"]);
        std::fs::write(dir.join("exports/a.scenes.json"), "{}").unwrap();
        std::fs::write(dir.join("exports/a.sounds.json"), r#"{"clips":[{"type":"voice","file":"mono.wav","at":0.2},{"type":"fx","file":"stereo.wav","at":1,"volume":0.5}]}"#).unwrap();
        let video = dir.join("exports/a.mp4");
        let clips = load(&video);
        assert_eq!(clips.len(), 2);
        assert_eq!(export(&dir, &video, &clips[..1], 2.0).unwrap(), "a-v2.mp4");
        let new = dir.join("exports/a-v2.mp4");
        assert_eq!((load(&new).len(), load(&video).len()), (1, 2));
        assert!(new.is_file() && dir.join("exports/a-v2.scenes.json").is_file());
        assert_eq!(next_version(&new), dir.join("exports/a-v3.mp4"));
        assert_eq!(export(&dir, &video, &clips, 2.0).unwrap(), "a-v3.mp4");
        assert!(export(&dir, &video, &[], 2.0).is_err());
        let (seconds, image) = wave(&dir.join("mono.wav"));
        assert!((seconds - 1.0).abs() < 0.05 && image.as_slice().iter().any(|p| p.a > 0));
        assert_eq!(wave(Path::new("")).0, 0.0);
        let (rows, names) = lanes(&[("fx", 0.0, 2.0), ("voice", 0.0, 3.0), ("fx", 1.0, 1.0), ("fx", 2.5, 1.0)]);
        assert_eq!((rows, names), (vec![1, 0, 2, 1], vec!["Giọng".to_string(), "Hiệu ứng".into(), "Hiệu ứng 2".into()]));
        assert!(export(&dir, &video, &[Clip { file: "../x.wav".into(), ..Default::default() }], 2.0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
