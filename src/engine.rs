// Trình phát thử: ffmpeg giải mã hình (RGBA) và tiếng (f32) qua pipe; đồng hồ là vị trí phát của loa.
use std::io::Read;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const MAX_HEIGHT: u32 = 960; // đủ cho khung xem, đỡ tốn băng thông pipe
const PRELOAD: f64 = 1.2; // giải mã sẵn đoạn kế trước ranh giới chừng này giây

fn command(program: &str) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.stdin(Stdio::null()).stderr(Stdio::null());
    c
}

#[derive(Clone, Copy, Debug)]
pub struct Info {
    /// 0 nếu file chỉ có tiếng
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration: f64,
    pub has_audio: bool,
    /// kích thước gốc sau khi xoay
    pub source: (u32, u32),
}

impl Info {
    pub fn has_video(&self) -> bool {
        self.width > 0
    }
}

pub fn parse_probe(json: &[u8]) -> Result<Info, String> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|_| "Không đọc được thông tin file")?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let has_audio = streams.iter().any(|s| s["codec_type"] == "audio");
    // ảnh bìa nhúng trong file nhạc cũng là "luồng hình": bỏ qua
    let video = streams.iter().find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1);
    if video.is_none() && !has_audio {
        return Err("File này không có hình hay tiếng".into());
    }
    let duration: f64 = v["format"]["duration"].as_str().and_then(|d| d.parse().ok()).filter(|d: &f64| d.is_finite() && *d > 0.0).ok_or("Không đọc được thời lượng")?;
    let Some(video) = video else {
        return Ok(Info { width: 0, height: 0, fps: 30.0, duration, has_audio, source: (0, 0) });
    };
    let (Some(mut w), Some(mut h)) = (video["width"].as_u64(), video["height"].as_u64()) else { return Err("Không đọc được kích thước".into()) };
    // video điện thoại lưu nằm ngang kèm cờ xoay; ffmpeg tự xoay khi giải mã nên phải đổi chiều
    if video["side_data_list"].as_array().into_iter().flatten().any(|d| d["rotation"].as_i64().is_some_and(|r| r.abs() % 180 == 90)) {
        std::mem::swap(&mut w, &mut h);
    }
    let fps = video["avg_frame_rate"].as_str().and_then(|s| s.split_once('/')).and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)).filter(|f| f.is_finite() && *f > 0.0).unwrap_or(30.0).min(60.0);
    let height = (h as u32).min(MAX_HEIGHT).max(2) & !1;
    let width = ((w as f64 * height as f64 / h as f64).round() as u32).max(2) & !1;
    Ok(Info { width, height, fps, duration, has_audio, source: (w as u32, h as u32) })
}

pub fn probe(path: &Path) -> Result<Info, String> {
    let o = command("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_type,width,height,avg_frame_rate:stream_disposition=attached_pic:stream_side_data=rotation:format=duration", "-of", "json"])
        .arg(path)
        .output()
        .map_err(|e| format!("Không chạy được ffprobe: {e}"))?;
    parse_probe(&o.stdout)
}

pub type Device = Option<Rc<rodio::MixerDeviceSink>>;

pub fn open_device() -> Device {
    rodio::DeviceSinkBuilder::open_default_sink().ok().map(|mut d| {
        d.log_on_drop(false);
        Rc::new(d)
    })
}

/// Tiếng từ ffmpeg. recv() chặn khi chưa có dữ liệu, nên đồng hồ không chạy vượt nội dung.
struct Pcm {
    rx: Receiver<Vec<f32>>,
    chunk: std::vec::IntoIter<f32>,
}
impl Iterator for Pcm {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        loop {
            if let Some(s) = self.chunk.next() {
                return Some(s);
            }
            self.chunk = self.rx.recv().ok()?.into_iter();
        }
    }
}
impl rodio::Source for Pcm {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(CHANNELS).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

fn pump(mut child_out: impl Read + Send + 'static, size: usize, tx: SyncSender<Vec<u8>>) {
    std::thread::spawn(move || {
        loop {
            let mut buf = vec![0u8; size];
            let mut filled = 0;
            while filled < size {
                match child_out.read(&mut buf[filled..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => filled += n,
                }
            }
            let last = filled < size;
            buf.truncate(filled);
            if filled > 0 && tx.send(buf).is_err() {
                return;
            }
            if last {
                return;
            }
        }
    });
}

/// Một lượt giải mã bắt đầu từ `start`. Bỏ đi là tiến trình ffmpeg bị tắt.
struct Stream {
    start: f64,
    frames: Receiver<Vec<u8>>,
    audio: Option<Pcm>,
    children: Vec<Child>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        for c in &mut self.children {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Stream {
    fn spawn(path: &Path, info: Info, start: f64, speed: f64) -> Result<Stream, String> {
        let at = format!("{:.4}", start.max(0.0));
        let (vtx, frames) = sync_channel(6);
        let mut stream = Stream { start, frames, audio: None, children: Vec::new() };
        if info.has_video() {
            let mut v = command("ffmpeg")
                .args(["-v", "error", "-ss", &at, "-i"])
                .arg(path)
                .args(["-map", "0:V:0", "-an", "-vf", &format!("fps={},scale={}:{}", info.fps, info.width, info.height), "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Không chạy được ffmpeg: {e}"))?;
            pump(v.stdout.take().unwrap(), (info.width * info.height * 4) as usize, vtx);
            stream.children.push(v);
        }
        if info.has_audio {
            let mut a = command("ffmpeg")
                .args(["-v", "error", "-ss", &at, "-i"])
                .arg(path)
                .args(["-vn", "-af", &format!("atempo={speed}"), "-ac", &CHANNELS.to_string(), "-ar", &RATE.to_string(), "-f", "f32le", "-"])
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Không chạy được ffmpeg: {e}"))?;
            let (btx, brx) = sync_channel::<Vec<u8>>(64);
            pump(a.stdout.take().unwrap(), 4096 * 4, btx);
            let (ftx, frx) = sync_channel::<Vec<f32>>(64);
            std::thread::spawn(move || {
                for bytes in brx {
                    let samples = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
                    if ftx.send(samples).is_err() {
                        return;
                    }
                }
            });
            stream.children.push(a);
            stream.audio = Some(Pcm { rx: frx, chunk: Vec::new().into_iter() });
        }
        Ok(stream)
    }
}

pub struct Frame {
    pub rgba: Vec<u8>,
    pub time: f64,
    /// khung này hiện trễ bao lâu so với đồng hồ (giây); chỉ có nghĩa khi đang phát
    pub late: f64,
}

pub struct Engine {
    path: PathBuf,
    pub info: Info,
    device: Device,
    sink: Option<rodio::Player>,
    stream: Stream,
    next_index: u64,
    pending: Option<(f64, Vec<u8>)>,
    pub shown: f64,
    pub playing: bool,
    pub speed: f64,
    clock_origin: Instant,
    clock_base: f64,
    need_first: bool,
    stale_audio: bool,
    /// các đoạn [a, b] phát lần lượt (xem thử bản cắt)
    segments: Vec<(f64, f64)>,
    segment: usize,
    prepared: Option<Stream>,
    pub switches: Vec<Duration>,
    switch_began: Option<Instant>,
}

impl Engine {
    pub fn open(path: &Path, device: Device) -> Result<Engine, String> {
        let info = probe(path)?;
        let stream = Stream::spawn(path, info, 0.0, 1.0)?;
        let mut e = Engine { path: path.into(), info, device, sink: None, stream, next_index: 0, pending: None, shown: 0.0, playing: false, speed: 1.0, clock_origin: Instant::now(), clock_base: 0.0, need_first: true, stale_audio: false, segments: Vec::new(), segment: 0, prepared: None, switches: Vec::new(), switch_began: None };
        e.attach_audio();
        Ok(e)
    }

    pub fn has_sound_output(&self) -> bool {
        self.sink.is_some()
    }

    fn attach_audio(&mut self) {
        self.sink = None; // bỏ player cũ trước để nó ngừng đọc luồng cũ
        if let (Some(device), Some(pcm)) = (&self.device, self.stream.audio.take()) {
            let player = rodio::Player::connect_new(device.mixer());
            player.pause();
            player.append(pcm);
            if self.playing && !self.need_first {
                player.play();
            }
            self.sink = Some(player);
        }
    }

    /// Thời điểm trong video theo đồng hồ chuẩn.
    pub fn clock(&self) -> f64 {
        let elapsed = match &self.sink {
            Some(s) => s.get_pos().as_secs_f64(),
            None if self.playing && !self.need_first => self.clock_origin.elapsed().as_secs_f64(),
            None => 0.0,
        };
        self.clock_base + elapsed * self.speed
    }

    fn adopt(&mut self, stream: Stream) {
        self.clock_base = stream.start;
        self.shown = stream.start;
        self.stream = stream;
        self.next_index = 0;
        self.pending = None;
        self.need_first = true;
        self.stale_audio = false;
        self.attach_audio();
    }

    pub fn seek(&mut self, t: f64) -> Result<(), String> {
        let t = t.clamp(0.0, (self.info.duration - 1.0 / self.info.fps).max(0.0));
        let s = Stream::spawn(&self.path, self.info, t, self.speed)?;
        self.adopt(s);
        Ok(())
    }

    pub fn set_playing(&mut self, on: bool) -> Result<(), String> {
        if on && (self.stale_audio || self.shown >= self.info.duration - 2.0 / self.info.fps) {
            // vừa đi từng khung (tiếng đã lệch) hoặc đang ở cuối video
            let from = if self.stale_audio { self.shown } else { 0.0 };
            self.seek(from)?;
        } else if !on && self.playing && self.sink.is_none() {
            self.clock_base = self.clock();
        }
        self.playing = on;
        self.clock_origin = Instant::now();
        if let Some(s) = &self.sink {
            if on && !self.need_first { s.play() } else { s.pause() }
        }
        Ok(())
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<(), String> {
        self.speed = speed.clamp(0.5, 2.0);
        self.seek(self.shown)
    }

    /// Tiến một khung lấy thẳng từ hàng đợi; lùi một khung phải giải mã lại.
    pub fn step(&mut self, dir: i32) -> Result<(), String> {
        self.set_playing(false)?;
        if dir < 0 {
            return self.seek(self.shown - 1.0 / self.info.fps);
        }
        self.need_first = true;
        self.stale_audio = true;
        Ok(())
    }

    /// true khi đang chờ khung đầu tiên (sau khi tua hoặc đi một khung).
    pub fn waiting(&self) -> bool {
        self.need_first
    }

    pub fn play_segments(&mut self, segments: Vec<(f64, f64)>) -> Result<(), String> {
        let Some(&(a, _)) = segments.first() else { return Ok(()) };
        self.segments = segments;
        self.segment = 0;
        self.prepared = None;
        self.switches.clear();
        self.seek(a)?;
        self.set_playing(true)
    }

    pub fn stop_segments(&mut self) {
        self.segments.clear();
        self.prepared = None;
    }

    fn next_frame(&mut self) -> Result<Option<(f64, Vec<u8>)>, ()> {
        if let Some(f) = self.pending.take() {
            return Ok(Some(f));
        }
        match self.stream.frames.try_recv() {
            Ok(buf) if buf.len() == (self.info.width * self.info.height * 4) as usize => {
                let t = self.stream.start + self.next_index as f64 / self.info.fps;
                self.next_index += 1;
                Ok(Some((t, buf)))
            }
            Ok(_) | Err(TryRecvError::Disconnected) => Err(()),
            Err(TryRecvError::Empty) => Ok(None),
        }
    }

    /// File chỉ có tiếng: không có khung hình, chỉ giữ đồng hồ và dừng ở cuối.
    fn tick_sound(&mut self) -> Result<Option<Frame>, String> {
        if self.need_first {
            self.need_first = false;
            self.clock_origin = Instant::now();
            if let (true, Some(s)) = (self.playing, &self.sink) {
                s.play();
            }
        }
        if self.playing {
            self.shown = self.clock().min(self.info.duration);
            if self.shown >= self.info.duration - 0.05 {
                self.set_playing(false)?;
            }
        }
        Ok(None)
    }

    /// Gọi liên tục từ vòng lặp giao diện; trả về khung cần vẽ (nếu có khung mới).
    pub fn tick(&mut self) -> Result<Option<Frame>, String> {
        if !self.info.has_video() {
            return self.tick_sound();
        }
        if self.need_first {
            return Ok(match self.next_frame() {
                Ok(Some((time, rgba))) => {
                    self.need_first = false;
                    self.shown = time;
                    if let Some(t) = self.switch_began.take() {
                        self.switches.push(t.elapsed());
                    }
                    if self.playing {
                        self.clock_origin = Instant::now();
                        if let Some(s) = &self.sink {
                            s.play();
                        }
                    }
                    Some(Frame { rgba, time, late: 0.0 })
                }
                Ok(None) => None,
                Err(()) => {
                    self.need_first = false;
                    self.set_playing(false)?;
                    None
                }
            });
        }
        if !self.playing {
            return Ok(None);
        }
        let clock = self.clock();
        if let Some(&(_, end)) = self.segments.get(self.segment) {
            let upcoming = self.segments.get(self.segment + 1).copied();
            if let Some((a, _)) = upcoming {
                if self.prepared.is_none() && end - clock < PRELOAD * self.speed {
                    self.prepared = Some(Stream::spawn(&self.path, self.info, a, self.speed)?);
                }
            }
            if clock >= end {
                match (upcoming, self.prepared.take()) {
                    (Some(_), Some(s)) => {
                        self.segment += 1;
                        self.switch_began = Some(Instant::now());
                        self.adopt(s);
                        return self.tick();
                    }
                    (Some((a, _)), None) => {
                        self.segment += 1;
                        self.switch_began = Some(Instant::now());
                        self.seek(a)?;
                    }
                    (None, _) => {
                        self.stop_segments();
                        self.set_playing(false)?;
                    }
                }
                return Ok(None);
            }
        }
        let mut latest = None;
        loop {
            match self.next_frame() {
                Ok(Some((t, buf))) if t <= clock => latest = Some((t, buf)),
                Ok(Some(f)) => {
                    self.pending = Some(f);
                    break;
                }
                Ok(None) => break,
                Err(()) => {
                    if latest.is_none() && clock >= self.info.duration - 2.0 / self.info.fps {
                        self.set_playing(false)?;
                    }
                    break;
                }
            }
        }
        Ok(latest.map(|(time, rgba)| {
            self.shown = time;
            Frame { rgba, time, late: clock - time }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_thong_tin_file() {
        let i = parse_probe(br#"{"streams":[{"codec_type":"video","width":1920,"height":1080,"avg_frame_rate":"30000/1001","side_data_list":[{"rotation":-90}]},{"codec_type":"audio"}],"format":{"duration":"5.5"}}"#).unwrap();
        assert_eq!((i.source, i.width, i.height, i.has_audio), ((1080, 1920), 540, 960, true), "video xoay phải đổi chiều");
        assert!((i.fps - 29.97).abs() < 0.01);
        let mp3 = parse_probe(br#"{"streams":[{"codec_type":"audio"},{"codec_type":"video","width":300,"height":300,"disposition":{"attached_pic":1}}],"format":{"duration":"2"}}"#).unwrap();
        assert!(!mp3.has_video() && mp3.has_audio, "ảnh bìa không phải video");
        assert!(parse_probe(br#"{"streams":[],"format":{"duration":"2"}}"#).is_err());
        assert!(parse_probe(br#"{"streams":[{"codec_type":"audio"}],"format":{}}"#).is_err());
    }
}
