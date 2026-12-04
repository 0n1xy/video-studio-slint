// Phim trên đĩa, giọng đọc, trộn tiếng, xuất video và lời nhắc nhờ Claude viết phim.
use crate::claude::hidden;
use crate::studio_art::{self, Mouths, Renderer};
use crate::studio_model::{Film, Kind};
use resvg::tiny_skia::Pixmap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

pub const FPS: f64 = 30.0;
pub const VOICE_NOT_INSTALLED: &str = "CHUA_CAI_GIONG";

pub fn films_dir(project: &Path) -> PathBuf {
    project.join("films")
}

/// Tên file không dấu từ tên phim.
pub fn slug(title: &str) -> String {
    const FOLD: &[(&str, char)] = &[("àáạảãâầấậẩẫăằắặẳẵ", 'a'), ("èéẹẻẽêềếệểễ", 'e'), ("ìíịỉĩ", 'i'), ("òóọỏõôồốộổỗơờớợởỡ", 'o'), ("ùúụủũưừứựửữ", 'u'), ("ỳýỵỷỹ", 'y'), ("đ", 'd')];
    let mut out = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        let c = FOLD.iter().find(|(set, _)| set.contains(c)).map_or(c, |(_, base)| *base);
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out: String = out.trim_end_matches('-').chars().take(60).collect();
    if out.is_empty() { "phim".into() } else { out }
}

/// Tên chưa dùng: `ten`, `ten-2`, `ten-3`…
pub fn free_stem(dir: &Path, stem: &str, extension: &str) -> String {
    (1..).map(|n| if n == 1 { stem.to_string() } else { format!("{stem}-{n}") }).find(|s| !dir.join(format!("{s}.{extension}")).exists()).expect("dãy tên vô hạn")
}

pub fn film_path(project: &Path, name: &str) -> Result<PathBuf, String> {
    crate::library::safe_join(&films_dir(project), &format!("{name}.json"))
}

/// Ghi qua file tạm rồi đổi tên, để mất điện giữa chừng không làm hỏng phim đang có.
pub fn save(project: &Path, name: &str, film: &Film) -> Result<(), String> {
    let path = film_path(project, name)?;
    std::fs::create_dir_all(films_dir(project)).map_err(|x| x.to_string())?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, film.to_json()).and_then(|()| std::fs::rename(&temp, &path)).map_err(|x| format!("Không lưu được phim: {x}"))
}

pub fn load(project: &Path, name: &str) -> Result<Film, String> {
    let text = std::fs::read_to_string(film_path(project, name)?).map_err(|x| format!("Không mở được phim: {x}"))?;
    Film::parse(&text)
}

pub struct FilmInfo {
    pub name: String,
    pub title: String,
    pub project: String,
    pub scenes: usize,
    pub seconds: f64,
    pub modified: u64,
}

/// Các phim đã lưu, mới sửa đứng trước. File hỏng vẫn hiện (theo tên file) để còn biết mà sửa.
pub fn list(project: &Path) -> Vec<FilmInfo> {
    let mut out: Vec<FilmInfo> = std::fs::read_dir(films_dir(project))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .map(|e| {
            let name = e.path().file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let modified = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            match load(project, &name) {
                Ok(f) => FilmInfo { title: f.title.clone(), project: f.project.clone(), scenes: f.scenes.len(), seconds: f.total(), name, modified },
                Err(_) => FilmInfo { title: format!("{name} (file lỗi)"), project: String::new(), scenes: 0, seconds: 0.0, name, modified },
            }
        })
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
    out
}

// ---------- Giọng đọc ----------

/// Biến môi trường chỉ tới tài nguyên đi kèm. Đặt cho cả tiến trình để `tts.py`, `stt.py` (do app hay Claude gọi) đều thấy.
pub const PACK_ENV: &str = "VS_PACK";

/// Tài nguyên đi kèm app: theo biến môi trường, nếu không thì thư mục `di-kem` cạnh file chạy.
pub fn find_pack(from_env: Option<PathBuf>, exe_dir: &Path) -> Option<PathBuf> {
    from_env.into_iter().chain([exe_dir.join("di-kem")]).find(|p| p.join("python/python.exe").is_file())
}

pub fn pack() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    find_pack(std::env::var_os(PACK_ENV).map(PathBuf::from), &exe_dir)
}

/// Gọi một lần lúc mở app, trước khi tạo luồng nào.
pub fn use_pack() {
    let Some(pack) = pack() else { return };
    let path = path_with_ffmpeg(&pack, std::env::var_os("PATH").unwrap_or_default());
    // SAFETY: gọi ở đầu main(), chưa có luồng nào khác đọc biến môi trường
    unsafe {
        std::env::set_var(PACK_ENV, pack);
        if let Some(path) = path {
            std::env::set_var("PATH", path);
        }
    }
}

/// PATH mới với ffmpeg đi kèm đứng đầu, để mọi nơi gọi ffmpeg (app, Python, Claude) dùng đúng bản này.
fn path_with_ffmpeg(pack: &Path, path: std::ffi::OsString) -> Option<std::ffi::OsString> {
    let dir = pack.join("ffmpeg");
    if !dir.join("ffmpeg.exe").is_file() || !dir.join("ffprobe.exe").is_file() {
        return None;
    }
    std::env::join_paths([dir].into_iter().chain(std::env::split_paths(&path))).ok()
}

/// Các Python dùng để chạy `tts.py`, thử lần lượt: bộ đi kèm app, rồi môi trường giọng đọc của dự án.
/// Gọi thẳng như vậy để không phụ thuộc `python` trong PATH (trên Windows đó có thể chỉ là lối tắt Store).
pub fn voice_pythons(project: &Path) -> Vec<PathBuf> {
    pythons(project, pack().as_deref())
}

fn pythons(project: &Path, pack: Option<&Path>) -> Vec<PathBuf> {
    let bundled = pack.map(|p| p.join("python/python.exe"));
    let own = Some(project.join(".studio/tts/venv/Scripts/python.exe")).filter(|p| p.is_file());
    bundled.into_iter().chain(own).chain(["python", "py"].map(PathBuf::from)).collect()
}

/// Chữ hiện trên phụ đề: bỏ thẻ <en> (thẻ chỉ để giọng đọc biết đoạn nào là tiếng Anh).
pub fn shown_text(text: &str) -> String {
    text.replace("<en>", "").replace("</en>", "")
}

/// Mã của một cặp (giọng, lời). Dùng FNV để không đổi giữa các bản build.
fn voice_key(voice: &str, text: &str) -> String {
    let hash = voice.bytes().chain([0]).chain(text.bytes()).fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{hash:016x}")
}

pub struct VoiceJob {
    pub id: u32,
    pub voice: String,
    pub text: String,
    pub key: String,
}

/// Những lời thoại chưa có tiếng, hoặc đã sửa chữ / đổi giọng sau lần tạo trước.
pub fn stale_lines(project: &Path, film: &Film) -> Vec<VoiceJob> {
    film.scenes
        .iter()
        .flat_map(|s| s.items.iter().filter(|i| i.kind == Kind::Line && !i.text.trim().is_empty()).map(move |i| (s, i)))
        .filter_map(|(scene, line)| {
            let speaker = scene.items.iter().find(|a| a.id == line.actor).map(|a| a.voice.as_str()).unwrap_or("");
            let voice = [line.voice.as_str(), speaker, film.voice.as_str()].into_iter().find(|v| !v.is_empty() && *v != "auto").unwrap_or("Ngọc Linh").to_string();
            let text = line.text.split_whitespace().collect::<Vec<_>>().join(" ");
            let key = voice_key(&voice, &text);
            let rel = format!("voice/{key}.wav");
            let ready = line.audio == rel && films_dir(project).join(&rel).is_file();
            (!ready).then_some(VoiceJob { id: line.id, voice, text, key })
        })
        .collect()
}

/// Điều cần nói khi bấm Phát mà người xem sẽ không nghe đủ tiếng.
/// `voiced` = số lời đang có file tiếng để phát, `stale` = số lời chưa có tiếng đúng với chữ hiện tại.
pub fn sound_note(has_device: bool, voiced: usize, stale: usize) -> Option<String> {
    match (has_device, voiced, stale) {
        (false, ..) => Some("Không mở được loa nên đang phát không tiếng. Kiểm tra thiết bị âm thanh rồi mở lại app.".into()),
        (true, 0, 0) => Some("Phim chưa có lời thoại nên không có tiếng.".into()),
        (true, 0, _) => Some("Phim chưa có giọng đọc nên đang phát không tiếng. Bấm \"Tạo giọng đọc\" rồi phát lại.".into()),
        (true, _, 0) => None,
        (true, _, n) => Some(format!("Còn {n} lời chưa có giọng đọc mới. Bấm \"Tạo giọng đọc\" để nghe đủ.")),
    }
}

/// `tts.py` vẫn báo thành công khi giọng Anh lỗi (nó đọc thay bằng giọng Việt, nghe rất sai); chỉ log lại.
fn english_failed(stderr: &str) -> bool {
    stderr.contains("Không đọc được tiếng Anh")
}

/// Mã của một bản trộn nghe thử. Tính cả cỡ và giờ sửa của từng file: giọng tạo lại vẫn giữ tên cũ.
pub fn mix_key(plan: &[(PathBuf, f64)], total: f64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    total.to_bits().hash(&mut h);
    for (path, at) in plan {
        let meta = std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()));
        (path, at.to_bits(), meta).hash(&mut h);
    }
    h.finish()
}

/// Kết quả tạo tiếng: (id lời thoại, đường dẫn tính từ films/, số giây).
pub type Voiced = Vec<(u32, String, f64)>;

/// Tạo tiếng bằng `.studio/tts/tts.py` (VieNeu, chạy trên máy). Chưa cài thì trả mã để giao diện hỏi trước khi tải.
pub fn make_voices(project: &Path, jobs: &[VoiceJob], allow_install: bool) -> Result<Voiced, String> {
    let out_dir = films_dir(project).join("voice");
    std::fs::create_dir_all(&out_dir).map_err(|x| x.to_string())?;
    let mut done = Voiced::new();
    let mut todo: Vec<&VoiceJob> = Vec::new();
    for job in jobs {
        match wav_seconds(&out_dir.join(format!("{}.wav", job.key))) {
            Some(seconds) => done.push((job.id, format!("voice/{}.wav", job.key), seconds)),
            None => todo.push(job),
        }
    }
    if todo.is_empty() {
        return Ok(done);
    }
    let script = project.join(".studio/tts/tts.py");
    if !script.is_file() {
        return Err("Dự án chưa có script giọng đọc (.studio/tts/tts.py).".into());
    }
    if !allow_install && pack().is_none() && !project.join(".studio/tts/venv/Scripts/python.exe").is_file() {
        return Err(VOICE_NOT_INSTALLED.into());
    }
    let mut voices: Vec<&str> = todo.iter().map(|j| j.voice.as_str()).collect();
    voices.sort_unstable();
    voices.dedup();
    for voice in voices {
        let batch: Vec<&&VoiceJob> = todo.iter().filter(|j| j.voice == voice).collect();
        let work = out_dir.join(format!(".tao-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).map_err(|x| x.to_string())?;
        let lines = work.join("cau.txt");
        std::fs::write(&lines, batch.iter().map(|j| j.text.as_str()).collect::<Vec<_>>().join("\n")).map_err(|x| x.to_string())?;
        let mut last = String::from("không tìm thấy Python");
        let mut made = false;
        for python in voice_pythons(project) {
            match hidden(&python.to_string_lossy()).current_dir(project).arg(&script).args(["--voice", voice, "--lines-file"]).arg(&lines).arg("--out-dir").arg(&work).env("PYTHONIOENCODING", "utf-8").stdin(Stdio::null()).output() {
                Ok(o) if o.status.success() => {
                    if english_failed(&String::from_utf8_lossy(&o.stderr)) {
                        let _ = std::fs::remove_dir_all(&work);
                        return Err("Không đọc được phần tiếng Anh (giọng bản xứ cần mạng). Kiểm tra mạng rồi bấm \"Tạo giọng đọc\" lại.".into());
                    }
                    made = true;
                    break;
                }
                Ok(o) => last = String::from_utf8_lossy(&o.stderr).lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"),
                Err(_) => {}
            }
        }
        if !made {
            let _ = std::fs::remove_dir_all(&work);
            return Err(format!("Không tạo được giọng \"{voice}\": {last}"));
        }
        for (i, job) in batch.iter().enumerate() {
            let source = work.join(format!("{:02}.wav", i + 1));
            let target = out_dir.join(format!("{}.wav", job.key));
            std::fs::rename(&source, &target).map_err(|x| format!("Thiếu file tiếng của câu \"{}\": {x}", job.text))?;
            let _ = std::fs::rename(source.with_extension("mouth.json"), target.with_extension("mouth.json"));
            let seconds = wav_seconds(&target).ok_or("File tiếng tạo ra bị lỗi.")?;
            done.push((job.id, format!("voice/{}.wav", job.key), seconds));
        }
        let _ = std::fs::remove_dir_all(&work);
    }
    Ok(done)
}

fn wav_seconds(path: &Path) -> Option<f64> {
    path.is_file().then(|| crate::engine::probe(path).ok().map(|i| i.duration)).flatten().filter(|d| *d > 0.0)
}

/// Nghỉ sau lời cuối của cảnh trước khi chuyển cảnh.
const TAIL: f64 = 0.4;

/// Gắn tiếng vào phim: lời dài bằng file tiếng, cảnh vừa khít với lời. Cảnh được nới ra nếu lời không đủ chỗ,
/// và thu lại nếu còn dư hơn `TAIL` (không thì người xem nghe im lặng trong lúc cảnh vẫn chạy).
pub fn apply_voices(film: &mut Film, voiced: &Voiced) {
    let mut touched = Vec::new();
    for (id, audio, seconds) in voiced {
        let Some((s, k)) = film.find(*id) else { continue };
        let item = &mut film.scenes[s].items[k];
        item.audio = audio.clone();
        item.dur = *seconds;
        if !touched.contains(&s) {
            touched.push(s);
        }
    }
    for s in touched {
        fit_scene(film, s);
    }
}

/// Đổi độ dài cảnh cho vừa lời đọc. true nếu có đổi.
fn fit_scene(film: &mut Film, s: usize) -> bool {
    let scene = &film.scenes[s];
    let spoken_until = scene.items.iter().filter(|i| i.kind == Kind::Line).map(|i| i.start + i.dur).fold(0.0, f64::max);
    let fit = ((spoken_until + TAIL) * 10.0 - 1e-6).ceil() / 10.0;
    // đủ chỗ cho lời thì thôi; dư quá một nhịp nghỉ thì thu lại; người dùng cố ý để dư ít thì giữ
    let wrong = scene.duration < spoken_until + 0.25 || scene.duration > fit + TAIL;
    if wrong {
        film.set_scene_duration(s, fit);
    }
    wrong
}

/// Chỉnh mọi cảnh có lời đã gắn tiếng cho vừa khít với tiếng (phim gắn tiếng từ trước khi có quy tắc này). true nếu có đổi.
pub fn fit_to_voices(film: &mut Film) -> bool {
    let voiced: Vec<usize> = (0..film.scenes.len()).filter(|&s| film.scenes[s].items.iter().any(|i| i.kind == Kind::Line && !i.audio.is_empty())).collect();
    voiced.into_iter().fold(false, |changed, s| fit_scene(film, s) | changed)
}

/// Khẩu hình của các lời đã có tiếng.
pub fn mouths(project: &Path, film: &Film) -> Mouths {
    film.scenes
        .iter()
        .flat_map(|s| &s.items)
        .filter(|i| i.kind == Kind::Line && !i.audio.is_empty())
        .filter_map(|i| {
            let wav = crate::library::safe_join(&films_dir(project), &i.audio).ok()?;
            let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(wav.with_extension("mouth.json")).ok()?).ok()?;
            Some((i.id, json["values"].as_array()?.iter().filter_map(|v| v.as_f64().map(|v| v as f32)).collect()))
        })
        .collect()
}

/// (file, giây bắt đầu tính từ đầu phim) của mọi lời đã có tiếng.
pub fn audio_plan(project: &Path, film: &Film) -> Vec<(PathBuf, f64)> {
    film.scenes
        .iter()
        .enumerate()
        .flat_map(|(n, s)| {
            let offset = film.scene_start(n);
            s.items.iter().filter(|i| i.kind == Kind::Line && !i.audio.is_empty()).map(move |i| (i, offset + i.start))
        })
        .filter_map(|(i, at)| crate::library::safe_join(&films_dir(project), &i.audio).ok().filter(|p| p.is_file()).map(|p| (p, at)))
        .collect()
}

/// Trộn mọi lời thoại thành một file tiếng dài bằng phim.
pub fn mix(plan: &[(PathBuf, f64)], total: f64, dest: &Path) -> Result<(), String> {
    let mut command = hidden("ffmpeg");
    command.args(["-v", "error", "-y"]);
    for (path, _) in plan {
        command.arg("-i").arg(path);
    }
    let mut filter: String = plan.iter().enumerate().map(|(i, (_, at))| format!("[{i}:a]aresample=48000,adelay={}:all=1[a{i}];", (at * 1000.0).round() as u64)).collect();
    filter += &(0..plan.len()).map(|i| format!("[a{i}]")).collect::<String>();
    filter += &format!("amix=inputs={}:normalize=0:dropout_transition=0,apad[a]", plan.len());
    let out = command.args(["-filter_complex", &filter, "-map", "[a]", "-t", &format!("{total:.3}"), "-ac", "2", "-ar", "48000"]).arg(dest).stdin(Stdio::null()).output().map_err(|x| format!("Không chạy được ffmpeg: {x}"))?;
    if out.status.success() { Ok(()) } else { Err(format!("Trộn tiếng thất bại: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or(""))) }
}

// ---------- Xuất ----------

fn raw_to_ffmpeg(w: u32, h: u32) -> std::process::Command {
    let mut c = hidden("ffmpeg");
    c.args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", "30", "-i", "-"]).stdin(Stdio::piped());
    c
}

pub fn save_png(frame: &Pixmap, dest: &Path) -> Result<(), String> {
    let mut child = raw_to_ffmpeg(frame.width(), frame.height()).args(["-frames:v", "1"]).arg(dest).spawn().map_err(|x| format!("Không chạy được ffmpeg: {x}"))?;
    child.stdin.take().ok_or("không mở được ffmpeg")?.write_all(frame.data()).map_err(|x| x.to_string())?;
    let ok = child.wait().map_err(|x| x.to_string())?.success();
    if ok { Ok(()) } else { Err("Không lưu được ảnh khung hình.".into()) }
}

/// Xuất phim vào `exports/` (không bao giờ ghi đè), kèm file danh sách cảnh. `progress` nhận 0..=100.
pub fn export(project: &Path, film: &Film, mut progress: impl FnMut(u32)) -> Result<String, String> {
    let exports = project.join("exports");
    std::fs::create_dir_all(&exports).map_err(|x| x.to_string())?;
    let stem = free_stem(&exports, &slug(&film.title), "mp4");
    let dest = exports.join(format!("{stem}.mp4"));
    let total = film.total();
    let frames = (total * FPS).round().max(1.0) as usize;
    let plan = audio_plan(project, film);
    let sound = std::env::temp_dir().join(format!("vs-phim-{}-{stem}.wav", std::process::id()));
    if !plan.is_empty() {
        mix(&plan, total, &sound)?;
    }
    let mouths = mouths(project, film);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    let mut renderers = (0..threads).map(|_| Renderer::new(project.to_path_buf())).collect::<Result<Vec<_>, _>>()?;
    let (w, h) = (film.width, film.height);
    let mut buffers = (0..threads).map(|_| Pixmap::new(w, h).ok_or("Cỡ khung không hợp lệ")).collect::<Result<Vec<_>, _>>()?;

    let mut command = raw_to_ffmpeg(w, h);
    if !plan.is_empty() {
        command.arg("-i").arg(&sound).args(["-map", "0:v", "-map", "1:a", "-c:a", "aac", "-b:a", "192k"]);
    }
    let mut child = command.args(["-c:v", "libx264", "-preset", "medium", "-crf", "20", "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-t", &format!("{total:.3}")]).arg(&dest).spawn().map_err(|x| format!("Không chạy được ffmpeg: {x}"))?;
    let mut pipe = child.stdin.take().ok_or("không mở được ffmpeg")?;
    let mut failed = None;
    for first in (0..frames).step_by(threads) {
        let count = threads.min(frames - first);
        std::thread::scope(|scope| {
            for (k, (renderer, buffer)) in renderers.iter_mut().zip(buffers.iter_mut()).take(count).enumerate() {
                let mouths = &mouths;
                scope.spawn(move || {
                    let (scene, t) = film.scene_at((first + k) as f64 / FPS);
                    renderer.draw(film, scene, t, mouths, buffer);
                });
            }
        });
        if let Some(x) = buffers.iter().take(count).find_map(|b| pipe.write_all(b.data()).err()) {
            failed = Some(format!("ffmpeg dừng giữa chừng: {x}"));
            break;
        }
        progress(((first + count) * 100 / frames) as u32);
    }
    drop(pipe);
    let status = child.wait().map_err(|x| x.to_string())?;
    let _ = std::fs::remove_file(&sound);
    if failed.is_some() || !status.success() {
        let _ = std::fs::remove_file(&dest); // đích chắc chắn do lần này tạo ra
        return Err(failed.unwrap_or_else(|| "ffmpeg báo lỗi khi xuất video.".into()));
    }
    let scenes: Vec<serde_json::Value> = film
        .scenes
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let words: Vec<String> = s.items.iter().filter(|x| x.kind == Kind::Line).map(|x| shown_text(&x.text)).collect();
            serde_json::json!({ "name": s.name, "start": film.scene_start(i), "end": film.scene_start(i) + s.duration, "text": words.join(" ") })
        })
        .collect();
    let _ = std::fs::write(exports.join(format!("{stem}.scenes.json")), serde_json::json!({ "scenes": scenes }).to_string());
    Ok(format!("{stem}.mp4"))
}

// ---------- Nhờ Claude viết phim ----------

/// Lời Claude trả lời ở lượt gần nhất (các dòng "bot" sau tin nhắn "user" cuối), để hiện ngay trong Studio.
pub fn last_answer(chat: &[(String, String)]) -> String {
    let turn = chat.iter().rposition(|(kind, _)| kind == "user").map_or(chat, |i| &chat[i + 1..]);
    turn.iter().filter(|(kind, _)| kind == "bot").map(|(_, text)| text.trim()).collect::<Vec<_>>().join("\n\n")
}

/// Mở đầu của mọi lời nhắc viết phim: side.rs nhận ra nó để không gắn yêu cầu giọng/khung của việc dựng Remotion.
pub const STUDIO_PROMPT_START: &str = "Viết một phim hoạt hình cho xưởng Studio";

/// Cách viết cho phim đỡ nhạt: dùng bộ skill viết kịch bản có sẵn trong dự án (yt-script) rồi tự duyệt.
const HOW_TO_WRITE: &str = "CÁCH VIẾT (làm đúng thứ tự, xong mới ghi file):
1. Hook: dùng skill yt-script. Viết 5 hook theo các công thức của nó, chấm bằng hookscore.py (điểm cho tiếng Việt chỉ để tham khảo, quyết định bằng việc ĐỌC TO xem có muốn xem tiếp không), chọn hook tốt nhất. Hook là lời thoại và chữ của cảnh đầu, vào việc ngay trong 3 giây: không chào hỏi, không \"Hôm nay mình sẽ…\".
2. Cấu trúc: hook → một câu hỏi hoặc mâu thuẫn người xem không bỏ qua được → mỗi cảnh một ý và hơn cảnh trước (leo thang hoặc bất ngờ) → trao đúng điều hook đã hứa → kết bằng một lời kêu gọi duy nhất.
3. Chống nhạt: dùng tình huống và ví dụ cụ thể của đời thường thay cho khái niệm; nhân vật có tính cách, đối đáp ngắn với nhau thay vì một người đọc bài; mỗi cảnh phải đổi ít nhất một thứ nhìn thấy được (nét mặt, động tác, đồ vật hay bối cảnh); hai cảnh liền nhau không giống bố cục; không câu nào giải thích điều hình ảnh đã cho thấy.
4. Tự duyệt: đọc lại toàn bộ lời đọc như đang nói to, gạch câu nhạt, câu thừa, câu vấp, viết lại rồi mới ghi file.
5. Điều có kiến thức thật thì tra nguồn bằng WebSearch và phải đúng sự thật; không chắc thì nói rõ với tôi.
Bỏ qua phần \"trả lại cho người dùng\" và câu hỏi đăng bài của skill: bạn không đăng gì.";

/// Danh sách phong cách của thư viện Lemo-Opuscar (nhóm, tên, mã), chép từ README của plugin.
const LEMO_STYLES: &str = include_str!("../assets/lemo_styles.tsv");

fn lemo_rows() -> Vec<(&'static str, &'static str, &'static str)> {
    LEMO_STYLES.lines().filter_map(|l| { let mut p = l.split('\t'); Some((p.next()?, p.next()?, p.next()?)) }).collect()
}

/// Chọn hai bước cho ngắn: nhóm trước (mục 0 = không dùng Lemo), rồi tên phong cách trong nhóm.
pub fn lemo_cats() -> Vec<String> {
    let mut cats = vec!["Không dùng Lemo".to_string()];
    for (c, _, _) in lemo_rows() {
        if !cats.iter().any(|x| x == c) {
            cats.push(c.to_string());
        }
    }
    cats
}

pub fn lemo_names(cat: usize) -> Vec<String> {
    let cats = lemo_cats();
    let Some(c) = cat.checked_sub(1).and_then(|i| cats.get(i + 1)) else { return vec![] };
    lemo_rows().into_iter().filter(|r| r.0 == c).map(|r| r.1.to_string()).collect()
}

/// Các phong cách để xếp thành lưới ảnh: (nhóm, vị trí trong nhóm, tên, mã). `filter` 0 = mọi nhóm, k = nhóm thứ k.
pub fn lemo_cards(filter: usize) -> Vec<(usize, usize, &'static str, &'static str)> {
    let cats = lemo_cats();
    let mut out = Vec::new();
    for cat in 1..cats.len() {
        for (pick, r) in lemo_rows().into_iter().filter(|r| r.0 == cats[cat]).enumerate() {
            if filter == 0 || filter == cat {
                out.push((cat, pick, r.1, r.2));
            }
        }
    }
    out
}

/// Lời nhắc làm phim bằng skill lemo-opuscar theo nhóm `cat` (0 = không dùng) và vị trí `pick` trong nhóm.
pub fn lemo_prompt(idea: &str, cat: usize, pick: usize) -> Option<String> {
    let cats = lemo_cats();
    let c = cats.get(cat).filter(|_| cat > 0)?;
    let (_, name, slug) = *lemo_rows().iter().filter(|r| r.0 == c).nth(pick)?;
    Some(format!("Làm một phim bằng skill lemo-opuscar, phong cách \"{name}\" (mã {slug}). Ý tưởng:\n\"\"\"\n{idea}\n\"\"\"\nLàm theo mục \"Phim phong cách Lemo-Opuscar\" trong CLAUDE.md của dự án."))
}

/// Ba kiểu lời nhắc: viết thẳng; chỉ đề xuất hướng để người dùng chọn; viết theo hướng người dùng đã chọn.
pub enum Brief<'a> {
    Direct,
    Outline,
    Choice(&'a str),
}

pub fn write_prompt(idea: &str, name: &str, portrait: bool, brief: Brief) -> String {
    let start = STUDIO_PROMPT_START;
    if let Brief::Outline = brief {
        return format!(
            "{start} của app. Ý tưởng:\n\"\"\"\n{idea}\n\"\"\"\n\nCHƯA ghi file và chưa tạo gì. Làm theo bước 1–3 của mục CÁCH VIẾT dưới đây rồi đề xuất để tôi chọn:\n- hai hook tốt nhất kèm điểm hookscore;\n- 3 hướng khác nhau, mỗi hướng gồm: hook (lời mở đầu), ý chính một dòng, diễn biến 3–5 ý, cách kết.\nTrả lời gọn bằng tiếng Việt ngay trong khung chat rồi DỪNG, chờ tôi chọn hướng.\n\n{HOW_TO_WRITE}"
        );
    }
    let chosen = match brief {
        Brief::Choice(c) => format!("\nTôi đã xem các hướng bạn đề xuất và chọn:\n\"\"\"\n{c}\n\"\"\"\nViết đúng hướng đó.\n"),
        _ => String::new(),
    };
    let join = |list: Vec<(&str, &str)>| list.iter().map(|(id, n)| format!("{id} ({n})")).collect::<Vec<_>>().join(", ");
    let (w, h) = if portrait { (1080, 1920) } else { (1920, 1080) };
    let example = crate::studio_model::sample();
    let first = Film { scenes: example.scenes[..1].to_vec(), ..example }.to_json();
    format!(
        "{start} của app. Ý tưởng:\n\"\"\"\n{idea}\n\"\"\"\n{chosen}\n{HOW_TO_WRITE}\n\nSau đó CHỈ ghi đúng một file `films/{name}.json` (JSON hợp lệ). Không dựng Remotion, không tạo video, không tạo giọng đọc: app tự vẽ, tự đọc và tự xuất.\n\nKhung phim: width {w}, height {h}.\nMã nhân vật: {}.\nMã đồ vật: {}.\nMã bối cảnh: {}.\nNét mặt (expression): {}.\nĐộng tác (action): {}; riêng walk cần thêm to_x.\nkind: actor, text, line, action, prop, photo. start và dur tính bằng giây từ đầu cảnh. x, y từ 0 đến 1 (nhân vật và đồ vật neo ở chân; chữ và ảnh neo ở giữa); scale là chiều cao so với khung (chữ: cỡ chữ, khoảng 0.07). Mỗi mục có id khác nhau; line và action trỏ tới nhân vật cùng cảnh qua trường actor (line của người dẫn chuyện thì actor 0). photo chỉ dùng ảnh đã có trong library/ (asset là đường dẫn như library/abc.jpg, text là chú thích); không tự bịa đường dẫn.\n\nQuy tắc: 4–12 cảnh, mỗi cảnh 3–8 giây; mỗi lời thoại ngắn, một câu, không chồng giờ nhau trong cùng cảnh, ước lượng 2,5 âm tiết mỗi giây; đoạn tiếng Anh trong lời đọc bọc trong <en>…</en>; chữ trên màn hình ngắn; chừa chỗ để nhân vật không che nhau.\n\nVí dụ một cảnh đúng định dạng:\n{first}\n\nGhi xong thì tóm tắt ngắn: hook đã chọn (và hai hook suýt chọn), thời lượng ước tính, các cảnh. App sẽ tự tạo giọng đọc sau đó.",
        join(studio_art::characters().collect()),
        join(studio_art::props().collect()),
        join(studio_art::BACKGROUNDS.to_vec()),
        join(studio_art::EXPRESSIONS.to_vec()),
        join(studio_art::ACTIONS.to_vec()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio_model::{Item, sample};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vs-slint-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn luu_mo_va_ten_file() {
        assert_eq!(slug("4 cách nói “Cảm Ơn”  (Đỉnh!)"), "4-cach-noi-cam-on-dinh");
        assert_eq!(slug("???"), "phim");
        let dir = temp("films");
        assert!(list(&dir).is_empty());
        save(&dir, "a", &sample()).unwrap();
        std::fs::write(films_dir(&dir).join("hong.json"), "{").unwrap();
        assert_eq!(load(&dir, "a").unwrap(), sample());
        let all = list(&dir);
        assert!(all.len() == 2 && all.iter().any(|f| f.name == "hong" && f.title.contains("lỗi")));
        assert_eq!(free_stem(&films_dir(&dir), "a", "json"), "a-2");
        assert!(film_path(&dir, "../x").is_err() && load(&dir, "khong-co").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn uu_tien_python_cua_bo_giong() {
        let dir = temp("python");
        assert_eq!(voice_pythons(&dir), [PathBuf::from("python"), PathBuf::from("py")]);
        let own = dir.join(".studio/tts/venv/Scripts/python.exe");
        std::fs::create_dir_all(own.parent().unwrap()).unwrap();
        std::fs::write(&own, "").unwrap();
        assert_eq!(voice_pythons(&dir)[0], own);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bo_giong_di_kem_duoc_uu_tien() {
        let dir = temp("goi-giong");
        let (exe_dir, set) = (dir.join("app"), dir.join("noi khac"));
        assert_eq!(find_pack(None, &exe_dir), None);
        let beside = exe_dir.join("di-kem");
        for pack in [&beside, &set] {
            std::fs::create_dir_all(pack.join("python")).unwrap();
            std::fs::write(pack.join("python/python.exe"), "").unwrap();
        }
        assert_eq!(find_pack(None, &exe_dir), Some(beside.clone()), "gói nằm cạnh app");
        assert_eq!(find_pack(Some(set.clone()), &exe_dir), Some(set.clone()), "biến môi trường được ưu tiên");
        assert_eq!(find_pack(Some(dir.join("sai")), &exe_dir), Some(beside.clone()), "biến trỏ sai thì bỏ qua");
        let venv = dir.join(".studio/tts/venv/Scripts/python.exe");
        std::fs::create_dir_all(venv.parent().unwrap()).unwrap();
        std::fs::write(&venv, "").unwrap();
        assert_eq!(pythons(&dir, Some(&beside))[..2], [beside.join("python/python.exe"), venv]);
        let old = std::ffi::OsString::from("system32");
        assert_eq!(path_with_ffmpeg(&beside, old.clone()), None, "gói không có ffmpeg thì giữ nguyên PATH");
        std::fs::create_dir_all(beside.join("ffmpeg")).unwrap();
        for exe in ["ffmpeg.exe", "ffprobe.exe"] {
            std::fs::write(beside.join("ffmpeg").join(exe), "").unwrap();
        }
        let new = path_with_ffmpeg(&beside, old).unwrap();
        assert_eq!(std::env::split_paths(&new).collect::<Vec<_>>(), [beside.join("ffmpeg"), PathBuf::from("system32")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bam_phat_ma_khong_co_tieng_thi_phai_bao() {
        assert!(sound_note(false, 5, 0).unwrap().contains("loa"));
        let silent = sound_note(true, 0, 5).unwrap();
        assert!(silent.contains("chưa có giọng đọc") && silent.contains("Tạo giọng đọc"), "{silent}");
        assert!(sound_note(true, 3, 2).unwrap().contains("2 lời"));
        assert!(sound_note(true, 0, 0).unwrap().contains("chưa có lời thoại"));
        assert_eq!(sound_note(true, 5, 0), None);
    }

    #[test]
    fn tieng_anh_phai_do_giong_anh_doc() {
        let lines: Vec<String> = sample().scenes.iter().flat_map(|s| s.items.iter().filter(|i| i.kind == Kind::Line).map(|i| i.text.clone())).collect();
        for english in ["thank you", "Thanks a million", "I really appreciate it", "You are a lifesaver"] {
            assert!(lines.iter().any(|l| l.contains(&format!("<en>{english}</en>"))), "phim mẫu chưa bọc: {english}");
        }
        // tts.py lui về giọng Việt khi giọng Anh lỗi: phải coi là hỏng, không giữ file đó
        assert!(english_failed("✓ a.wav\n! Không đọc được tiếng Anh 'Car' (TimeoutError: ); dùng giọng Việt thay thế\n"));
        assert!(!english_failed("✓ 01.wav (1.9s)\n"));
    }

    #[test]
    fn tao_lai_giong_thi_phai_tron_lai() {
        let dir = temp("ma-tron");
        let wav = dir.join("a.wav");
        std::fs::write(&wav, [0u8; 10]).unwrap();
        let plan = vec![(wav.clone(), 1.0)];
        let first = mix_key(&plan, 5.0);
        assert_eq!(mix_key(&plan, 5.0), first, "không đổi gì thì dùng lại bản trộn");
        assert_ne!(mix_key(&plan, 6.0), first);
        std::fs::write(&wav, [0u8; 20]).unwrap();
        assert_ne!(mix_key(&plan, 5.0), first, "file tiếng được tạo lại dưới cùng tên");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn canh_thu_ngan_khi_giong_het() {
        let first_line = |film: &Film| film.scenes[0].items.iter().find(|i| i.kind == Kind::Line).unwrap().id;
        let mut film = sample(); // cảnh đầu dài 5 giây, lời bắt đầu ở 0.5
        let id = first_line(&film);
        apply_voices(&mut film, &vec![(id, "voice/a.wav".into(), 2.0)]);
        let d = film.scenes[0].duration;
        assert!((2.85..=3.05).contains(&d), "giọng hết lúc 2.5 thì cảnh còn chừng 0.4 giây nữa: {d}");
        assert!(film.scenes[0].items.iter().all(|i| i.start + i.dur <= d + 1e-6), "mục khác bị cắt cho vừa cảnh");
        // người dùng cố ý để dư chút ít (không quá 0.4 giây sau phần đệm) thì giữ nguyên
        let mut film = sample();
        film.set_scene_duration(0, 3.2);
        apply_voices(&mut film, &vec![(id, "voice/a.wav".into(), 2.0)]);
        assert!((film.scenes[0].duration - 3.2).abs() < 1e-9);
        // cảnh khác không có lời vừa gắn thì không bị đụng
        assert_eq!(film.scenes[1].duration, sample().scenes[1].duration);
        // phim đã gắn tiếng từ trước (cảnh còn dài): chỉnh lại một lần là đủ
        let mut old = sample();
        let (a, b) = (first_line(&old), old.scenes[1].items.iter().find(|i| i.kind == Kind::Line).unwrap().id);
        for (id, secs) in [(a, 2.0), (b, 3.0)] {
            let (s, k) = old.find(id).unwrap();
            old.scenes[s].items[k].audio = "voice/x.wav".into();
            old.scenes[s].items[k].dur = secs;
        }
        assert!(fit_to_voices(&mut old));
        assert!((2.85..=3.05).contains(&old.scenes[0].duration) && (3.85..=4.05).contains(&old.scenes[1].duration), "{} {}", old.scenes[0].duration, old.scenes[1].duration);
        assert_eq!(old.scenes[2].duration, sample().scenes[2].duration, "cảnh chưa có tiếng thì giữ nguyên");
        assert!(!fit_to_voices(&mut old), "chỉnh xong rồi thì không đổi nữa");
    }

    #[test]
    fn loi_cu_loi_moi_va_noi_canh() {
        let dir = temp("voice");
        let mut film = sample();
        let jobs = stale_lines(&dir, &film);
        assert_eq!(jobs.len(), 5);
        assert!(jobs.iter().all(|j| j.voice == "Ngọc Linh"));
        assert_eq!(make_voices(&dir, &jobs, false).unwrap_err(), "Dự án chưa có script giọng đọc (.studio/tts/tts.py).");
        std::fs::create_dir_all(dir.join(".studio/tts")).unwrap();
        std::fs::write(dir.join(".studio/tts/tts.py"), "").unwrap();
        assert_eq!(make_voices(&dir, &jobs, false).unwrap_err(), VOICE_NOT_INSTALLED, "chưa cài thì phải hỏi trước, không tự tải");
        // giả như đã tạo xong câu đầu, dài hơn cảnh
        let job = &jobs[0];
        std::fs::create_dir_all(films_dir(&dir).join("voice")).unwrap();
        let wav = films_dir(&dir).join(format!("voice/{}.wav", job.key));
        assert!(hidden("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=6.5"]).arg(&wav).status().unwrap().success());
        std::fs::write(wav.with_extension("mouth.json"), r#"{"values":[0.9,0.1]}"#).unwrap();
        let voiced = make_voices(&dir, &jobs[..1], false).unwrap();
        apply_voices(&mut film, &voiced);
        let line = film.item(job.id).unwrap().clone();
        assert!((line.dur - 6.5).abs() < 0.05 && film.scenes[0].duration >= line.start + 6.7, "cảnh phải nới ra: {}", film.scenes[0].duration);
        assert_eq!(stale_lines(&dir, &film).len(), 4);
        assert_eq!(mouths(&dir, &film)[&job.id], [0.9, 0.1]);
        film.item_mut(job.id).unwrap().text = "đã sửa".into();
        assert_eq!(stale_lines(&dir, &film).len(), 5, "sửa chữ thì tiếng cũ không còn đúng");
        film.item_mut(job.id).unwrap().audio = "../ngoai.wav".into();
        assert!(audio_plan(&dir, &film).is_empty());
        assert_eq!(shown_text("Nói <en>thank you</en> nhé"), "Nói thank you nhé");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ffmpeg thật: xuất phim ngắn có tiếng, đúng độ dài, không ghi đè bản trước.
    #[test]
    fn xuat_phim_that() {
        let dir = temp("export");
        let mut film = Film { title: "Phim thử".into(), ..Default::default() };
        film.set_scene_duration(0, 1.0);
        let line = film.add(0, Item { start: 0.2, dur: 0.5, ..Item::new(Kind::Line) });
        std::fs::create_dir_all(films_dir(&dir).join("voice")).unwrap();
        assert!(hidden("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=500:duration=0.5"]).arg(films_dir(&dir).join("voice/a.wav")).status().unwrap().success());
        film.item_mut(line).unwrap().audio = "voice/a.wav".into();
        let mut steps = Vec::new();
        let first = export(&dir, &film, |p| steps.push(p)).unwrap();
        assert_eq!((first.as_str(), steps.last()), ("phim-thu.mp4", Some(&100)));
        let info = crate::engine::probe(&dir.join("exports").join(&first)).unwrap();
        assert!(info.has_audio && info.source == (1920, 1080) && (info.duration - 1.0).abs() < 0.12, "{info:?}", info = (info.has_audio, info.source, info.duration));
        assert!(dir.join("exports/phim-thu.scenes.json").is_file());
        assert_eq!(export(&dir, &film, |_| {}).unwrap(), "phim-thu-2.mp4");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loi_nhac_viet_phim() {
        let p = write_prompt("kể chuyện Thánh Gióng", "thanh-giong", true, Brief::Direct);
        assert!(p.starts_with(STUDIO_PROMPT_START) && p.contains("films/thanh-giong.json") && p.contains("width 1080, height 1920") && p.contains("co-giao") && p.contains("thanh-co") && p.contains("<en>"));
        let example = &p[p.find("{\n").unwrap()..p.rfind("\n}").unwrap() + 2];
        assert_eq!(Film::parse(example).unwrap().scenes.len(), 1, "ví dụ trong lời nhắc phải đúng định dạng");
        for step in ["yt-script", "hookscore.py", "Chống nhạt", "Tự duyệt", "ĐỌC TO"] {
            assert!(p.contains(step), "lời nhắc thiếu bước viết: {step}");
        }
    }

    #[test]
    fn chon_phong_cach_lemo() {
        let cats = lemo_cats();
        assert_eq!(cats.len(), 16, "15 nhóm + mục không dùng");
        assert_eq!((1..cats.len()).map(|c| lemo_names(c).len()).sum::<usize>(), 99);
        assert!(lemo_prompt("ý", 0, 0).is_none(), "nhóm 0 là không dùng");
        let all = lemo_cards(0);
        assert_eq!(all.len(), 99);
        assert!(all.iter().all(|c| crate::lemo_thumbs::THUMBS.iter().any(|t| t.0 == c.3)), "mỗi phong cách có ảnh xem trước");
        assert_eq!(lemo_cards(2).len(), lemo_names(2).len());
        let c = cats.iter().position(|l| l == "Traditional Crafts").expect("có nhóm");
        let i = lemo_names(c).iter().position(|n| n == "Ukiyo-e").expect("có Ukiyo-e");
        let p = lemo_prompt("kể chuyện", c, i).unwrap();
        assert!(p.contains("lemo-opuscar") && p.contains("\"Ukiyo-e\"") && p.contains("ukiyoe") && p.contains("kể chuyện") && !p.starts_with(STUDIO_PROMPT_START));
        assert!(lemo_prompt("ý", c, 99).is_none());
    }

    #[test]
    fn lay_phan_tra_loi_cua_claude() {
        let rows = |v: &[(&str, &str)]| v.iter().map(|(k, t)| (k.to_string(), t.to_string())).collect::<Vec<_>>();
        let chat = rows(&[("user", "cũ"), ("bot", "câu trả lời cũ"), ("user", "Đề xuất hướng"), ("tool", "Skill · yt-script"), ("bot", "Hướng 1: …"), ("bot", "Hướng 2: …"), ("tool", "Bash · hookscore")]);
        assert_eq!(last_answer(&chat), "Hướng 1: …\n\nHướng 2: …", "chỉ lấy lời của lượt gần nhất, bỏ dòng công cụ");
        assert_eq!(last_answer(&rows(&[("user", "x"), ("tool", "t")])), "");
        assert_eq!(last_answer(&[]), "");
    }

    #[test]
    fn chon_huong_truoc_roi_moi_viet() {
        let outline = write_prompt("ý", "n", false, Brief::Outline);
        assert!(outline.starts_with(STUDIO_PROMPT_START) && outline.contains("CHƯA ghi file") && outline.contains("DỪNG") && !outline.contains("films/n.json"), "bước đề xuất không được bảo Claude ghi file");
        let chosen = write_prompt("ý", "n", false, Brief::Choice("hướng 2, hook B"));
        assert!(chosen.starts_with(STUDIO_PROMPT_START) && chosen.contains("hướng 2, hook B") && chosen.contains("films/n.json") && chosen.contains("width 1920, height 1080"), "bước viết phải đủ định dạng vì phiên cũ có thể không nối lại được");
    }
}
