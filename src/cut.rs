// Cắt video: phép tính trên các đoạn giữ lại, dò khoảng lặng và xuất thành MỘT file mới. File gốc không bao giờ bị sửa.
use crate::claude::hidden;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// Đoạn [a, b] tính bằng giây trong video GỐC; thứ tự trong mảng là thứ tự khi phát và khi xuất.
pub type Seg = (f64, f64);

/// Đoạn ngắn hơn mức này coi như không có.
const MIN: f64 = 0.1;
/// shortcut: toàn bộ bộ lọc nằm trên dòng lệnh (Windows giới hạn ~32k ký tự); cần nhiều đoạn hơn thì ghi ra file.
const MAX_SEGMENTS: usize = 150;

pub fn total(segs: &[Seg]) -> f64 {
    segs.iter().map(|(a, b)| b - a).sum()
}

/// Tách đoạn thứ i tại thời điểm t; None nếu t quá sát mép.
pub fn split(segs: &[Seg], i: usize, t: f64) -> Option<Vec<Seg>> {
    let &(a, b) = segs.get(i)?;
    if t - a < MIN || b - t < MIN {
        return None;
    }
    let mut out = segs.to_vec();
    out.splice(i..=i, [(a, t), (t, b)]);
    Some(out)
}

/// Đổi chỗ đoạn i với đoạn bên cạnh (dir = -1 | 1); None nếu đã ở đầu/cuối.
pub fn shift(segs: &[Seg], i: usize, dir: i32) -> Option<Vec<Seg>> {
    let j = i.checked_add_signed(dir as isize).filter(|j| *j < segs.len() && i < segs.len())?;
    let mut out = segs.to_vec();
    out.swap(i, j);
    Some(out)
}

/// Bỏ các khoảng lặng khỏi từng đoạn, chừa lại `PAD` giây mỗi bên để không cụt chữ. Giữ thứ tự đoạn.
pub fn remove_silences(segs: &[Seg], silences: &[Seg]) -> Vec<Seg> {
    const PAD: f64 = 0.12;
    let cuts: Vec<Seg> = silences.iter().map(|&(s, e)| (if s <= 0.05 { 0.0 } else { s + PAD }, e - PAD)).filter(|(s, e)| e - s >= MIN).collect();
    let mut out = Vec::new();
    for &(a, b) in segs {
        let mut from = a;
        for &(s, e) in &cuts {
            if e <= from || s >= b {
                continue;
            }
            if s - from >= MIN {
                out.push((from, s));
            }
            from = from.max(e);
        }
        if b - from >= MIN {
            out.push((from, b));
        }
    }
    out
}

/// Đoạn chứa thời điểm t, ưu tiên đoạn `hint` khi t nằm trong nó. None nếu t đã bị cắt bỏ.
pub fn index_at(segs: &[Seg], t: f64, hint: usize) -> Option<usize> {
    let inside = |s: &Seg| t >= s.0 - 0.01 && t < s.1 - 0.01;
    if segs.get(hint).is_some_and(inside) { Some(hint) } else { segs.iter().position(inside) }
}

/// Các đoạn cần phát khi bấm phát ở thời điểm t: phần còn lại của đoạn đang đứng rồi lần lượt các đoạn sau.
pub fn play_from(segs: &[Seg], t: f64, hint: usize) -> Vec<Seg> {
    match index_at(segs, t, hint) {
        Some(i) => std::iter::once((t.max(segs[i].0), segs[i].1)).chain(segs[i + 1..].iter().copied()).collect(),
        None => segs.to_vec(),
    }
}

/// Vị trí trên timeline (0..1 theo tổng độ dài giữ lại) -> (đoạn, giây trong video gốc).
pub fn at_fraction(segs: &[Seg], fraction: f64) -> Option<(usize, f64)> {
    let mut left = fraction.clamp(0.0, 1.0) * total(segs);
    for (i, &(a, b)) in segs.iter().enumerate() {
        if left < b - a || i + 1 == segs.len() {
            return Some((i, a + left.min(b - a - 0.001)));
        }
        left -= b - a;
    }
    None
}

/// Ngược lại: giây `t` trong đoạn i -> vị trí 0..1 trên timeline.
pub fn fraction_of(segs: &[Seg], i: usize, t: f64) -> f64 {
    let Some(&(a, b)) = segs.get(i) else { return 0.0 };
    (total(&segs[..i]) + (t - a).clamp(0.0, b - a)) / total(segs)
}

pub fn parse_silences(log: &str, duration: f64) -> Vec<Seg> {
    let num = |l: &str, key: &str| l.split(key).nth(1).and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse::<f64>().ok());
    let mut out = Vec::new();
    let mut open = None;
    for l in log.lines() {
        if let Some(s) = num(l, "silence_start:") {
            open = Some(s.max(0.0));
        } else if let (Some(end), Some(start)) = (num(l, "silence_end:"), open) {
            out.push((start, end.min(duration)));
            open = None;
        }
    }
    if let Some(start) = open {
        out.push((start, duration)); // lặng tới hết file
    }
    out
}

pub fn silences(src: &Path, noise_db: f64, min_dur: f64) -> Result<Vec<Seg>, String> {
    let info = crate::engine::probe(src)?;
    if !info.has_audio {
        return Err("Video không có tiếng nên không dò được khoảng lặng.".into());
    }
    let filter = format!("silencedetect=n={}dB:d={}", noise_db.clamp(-80.0, -10.0), min_dur.clamp(0.1, 10.0));
    let out = hidden("ffmpeg").args(["-hide_banner", "-nostats", "-i"]).arg(src).args(["-vn", "-af", &filter, "-f", "null", "-"]).stdin(Stdio::null()).output().map_err(|x| format!("Không chạy được ffmpeg: {x}"))?;
    if !out.status.success() {
        return Err("ffmpeg không đọc được video này.".into());
    }
    Ok(parse_silences(&String::from_utf8_lossy(&out.stderr), info.duration))
}

/// Ghép các đoạn theo đúng thứ tự đưa vào (được phép đảo thứ tự). Không bao giờ ghi đè.
pub fn render(src: &Path, dest: &Path, segments: &[Seg]) -> Result<(), String> {
    if segments.is_empty() {
        return Err("Chưa còn đoạn nào để xuất.".into());
    }
    if segments.len() > MAX_SEGMENTS {
        return Err(format!("Tối đa {MAX_SEGMENTS} đoạn mỗi lần xuất (đang có {}).", segments.len()));
    }
    if dest.exists() {
        return Err("File đích đã tồn tại.".into());
    }
    let info = crate::engine::probe(src)?;
    if !info.has_video() {
        return Err("File này không có hình để cắt.".into());
    }
    let mut filter = String::new();
    let mut inputs = String::new();
    for (i, &(a, b)) in segments.iter().enumerate() {
        if !(a.is_finite() && b.is_finite() && a >= 0.0 && b > a && a < info.duration) {
            return Err(format!("Đoạn {} không hợp lệ.", i + 1));
        }
        filter += &format!("[0:v]trim=start={a:.3}:end={b:.3},setpts=PTS-STARTPTS[v{i}];");
        inputs += &format!("[v{i}]");
        if info.has_audio {
            // fade 10ms hai đầu để chỗ nối không bị "bụp"
            let len = b.min(info.duration) - a;
            filter += &format!("[0:a]atrim=start={a:.3}:end={b:.3},asetpts=PTS-STARTPTS,afade=t=in:d=0.01,afade=t=out:st={:.3}:d=0.01[a{i}];", (len - 0.01).max(0.0));
            inputs += &format!("[a{i}]");
        }
    }
    filter += &format!("{inputs}concat=n={}:v=1:a={}[v]{}", segments.len(), u8::from(info.has_audio), if info.has_audio { "[a]" } else { "" });
    let mut c = hidden("ffmpeg");
    c.args(["-v", "error", "-n", "-i"]).arg(src).args(["-filter_complex", &filter, "-map", "[v]"]);
    if info.has_audio {
        c.args(["-map", "[a]", "-c:a", "aac", "-b:a", "192k"]);
    }
    let out = c.args(["-c:v", "libx264", "-preset", "medium", "-crf", "19", "-pix_fmt", "yuv420p", "-movflags", "+faststart"]).arg(dest).stdin(Stdio::null()).output().map_err(|x| format!("Không chạy được ffmpeg: {x}"))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(dest); // không để lại file dở (đích chắc chắn do lần chạy này tạo)
        return Err(format!("Xuất bản cắt thất bại: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")));
    }
    Ok(())
}

/// Tên chưa có trong thư mục: `ten-cat.mp4`, rồi `ten-cat (2).mp4`…
pub fn free_name(dir: &Path, src: &Path, suffix: &str) -> PathBuf {
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    (1..).map(|n| dir.join(if n == 1 { format!("{stem}{suffix}.mp4") } else { format!("{stem}{suffix} ({n}).mp4") })).find(|p| !p.exists()).expect("dãy tên vô hạn")
}

/// Xuất vào `exports/` với tên `<tên gốc>-cat.mp4`. Trả về tên file mới.
pub fn export(exports: &Path, src: &Path, segments: &[Seg]) -> Result<String, String> {
    std::fs::create_dir_all(exports).map_err(|x| x.to_string())?;
    let dest = free_name(exports, src, "-cat");
    render(src, &dest, segments)?;
    Ok(dest.file_name().unwrap_or_default().to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &[Seg], b: &[Seg]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x.0 - y.0).abs() < 1e-6 && (x.1 - y.1).abs() < 1e-6)
    }

    #[test]
    fn tach_doi_cho_va_bo_lang() {
        let s = vec![(0.0, 10.0)];
        let two = split(&s, 0, 4.0).unwrap();
        assert_eq!(two, [(0.0, 4.0), (4.0, 10.0)]);
        assert!(split(&s, 0, 0.05).is_none() && split(&s, 0, 9.95).is_none() && split(&s, 3, 1.0).is_none());
        assert_eq!(shift(&two, 0, 1).unwrap(), [(4.0, 10.0), (0.0, 4.0)]);
        assert!(shift(&two, 0, -1).is_none() && shift(&two, 1, 1).is_none() && shift(&two, 5, -1).is_none());
        // lặng ở đầu được cắt sát 0; lặng giữa chừa 0,12 s mỗi bên; lặng quá ngắn giữ nguyên
        let kept = remove_silences(&s, &[(0.0, 1.0), (3.0, 4.0), (6.0, 6.3)]);
        assert!(near(&kept, &[(0.88, 3.12), (3.88, 10.0)]), "{kept:?}");
        let log = "[x] silence_start: -0.01\n[x] silence_end: 1.5 | silence_duration: 1.51\n[x] silence_start: 4\n";
        assert_eq!(parse_silences(log, 6.0), [(0.0, 1.5), (4.0, 6.0)]);
    }

    #[test]
    fn vi_tri_tren_timeline_theo_thu_tu_da_dao() {
        let segs = vec![(6.0, 10.0), (0.0, 2.0)]; // tổng 6 s
        assert_eq!(index_at(&segs, 1.0, 0), Some(1));
        assert_eq!(index_at(&segs, 4.0, 0), None);
        assert_eq!(play_from(&segs, 7.0, 0), [(7.0, 10.0), (0.0, 2.0)]);
        assert_eq!(play_from(&segs, 4.0, 0), segs);
        let (i, t) = at_fraction(&segs, 5.0 / 6.0).unwrap();
        assert!(i == 1 && (t - 1.0).abs() < 1e-6, "{i} {t}");
        let (i, t) = at_fraction(&segs, 1.0).unwrap();
        assert!(i == 1 && t < 2.0 && t > 1.99);
        assert!((fraction_of(&segs, 1, 1.0) - 5.0 / 6.0).abs() < 1e-9);
        assert_eq!(at_fraction(&[], 0.5), None);
    }

    /// ffmpeg thật: 1s tiếng, 1s lặng, 1s tiếng -> dò đúng chỗ lặng; giữ 2 đoạn (đảo thứ tự) ra ~2s.
    #[test]
    fn do_lang_va_cat_that() {
        let dir = std::env::temp_dir().join(format!("vs-slint-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("a.mp4");
        let made = hidden("ffmpeg").args(["-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=30:duration=3", "-f", "lavfi", "-i", "aevalsrc='if(between(t,1,2),0,0.5*sin(2*PI*440*t))':d=3", "-pix_fmt", "yuv420p", "-shortest"]).arg(&src).status().unwrap();
        assert!(made.success());
        let s = silences(&src, -40.0, 0.3).unwrap();
        assert!(s.len() == 1 && (s[0].0 - 1.0).abs() < 0.1 && (s[0].1 - 2.0).abs() < 0.1, "{s:?}");
        let name = export(&dir, &src, &[(2.0, 3.0), (0.0, 1.0)]).unwrap();
        assert_eq!(name, "a-cat.mp4");
        let made = crate::engine::probe(&dir.join(&name)).unwrap();
        assert!((made.duration - 2.0).abs() < 0.12 && made.has_audio, "{}", made.duration);
        assert_eq!(free_name(&dir, &src, "-cat"), dir.join("a-cat (2).mp4"));
        assert!(render(&src, &dir.join("c.mp4"), &[(2.0, 1.0)]).is_err());
        assert!(render(&src, &dir.join(&name), &[(0.0, 1.0)]).is_err(), "không được ghi đè");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
