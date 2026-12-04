// Tự đo trình phát, không mở cửa sổ: video-studio-slint --test video.mp4 (video cần dài từ 14 giây)
use crate::engine::Engine;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn stats(values: &[f64]) -> String {
    if values.is_empty() {
        return "khong co khung nao".into();
    }
    let mut v: Vec<f64> = values.to_vec();
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize] * 1000.0;
    format!("{} khung, tre giua {:.1} ms, 95% duoi {:.1} ms, te nhat {:.1} ms", v.len(), at(0.5), at(0.95), at(1.0))
}

/// Chạy engine tới khi `done`; trả về các khung đã nhận. Quá `limit` thì báo lỗi.
fn drive(e: &mut Engine, limit: f64, mut done: impl FnMut(&Engine, &[(f64, f64)]) -> bool) -> Result<Vec<(f64, f64)>, String> {
    let began = Instant::now();
    let mut got = Vec::new();
    while !done(e, &got) {
        if let Some(f) = e.tick()? {
            got.push((f.time, f.late));
        }
        if began.elapsed().as_secs_f64() > limit {
            return Err(format!("quá {limit} giây mà chưa xong (đã nhận {} khung, đồng hồ {:.2})", got.len(), e.clock()));
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(got)
}

fn first_frame(e: &mut Engine) -> Result<(f64, Duration), String> {
    let began = Instant::now();
    let got = drive(e, 10.0, |_, g| !g.is_empty())?;
    Ok((got[0].0, began.elapsed()))
}

fn ms(list: &[Duration]) -> String {
    let max = list.iter().max().copied().unwrap_or_default().as_secs_f64() * 1000.0;
    let avg = list.iter().map(Duration::as_secs_f64).sum::<f64>() / list.len().max(1) as f64 * 1000.0;
    format!("trung binh {avg:.0} ms, lau nhat {max:.0} ms ({} lan)", list.len())
}

pub fn test(path: PathBuf) -> Result<(), String> {
    let began = Instant::now();
    let mut e = Engine::open(&path, crate::engine::open_device())?;
    first_frame(&mut e)?;
    let info = e.info;
    println!("mo file -> khung dau: {:.0} ms | {}x{} {:.2}fps {:.1}s | loa: {}", began.elapsed().as_secs_f64() * 1000.0, info.width, info.height, info.fps, info.duration, e.has_sound_output());
    if info.duration < 14.0 {
        return Err("video cần dài từ 14 giây".into());
    }

    e.set_playing(true)?;
    let wall = Instant::now();
    let got = drive(&mut e, 20.0, |_, _| wall.elapsed().as_secs_f64() >= 8.0)?;
    let (clock, real) = (e.clock(), wall.elapsed().as_secs_f64());
    e.set_playing(false)?;
    println!("phat 8s: {} (ky vong ~{:.0} khung)", stats(&got.iter().map(|g| g.1).collect::<Vec<_>>()), info.fps * 8.0);
    println!("  dong ho loa di {clock:.3}s trong {real:.3}s that, lech {:.0} ms", (clock - real) * 1000.0);

    let mut took = Vec::new();
    let mut worst_position: f64 = 0.0;
    for i in 0..12 {
        let target = ((i * 7 + 3) % 12) as f64 / 12.0 * (info.duration - 1.0);
        let t0 = Instant::now();
        e.seek(target)?;
        let (time, _) = first_frame(&mut e)?;
        took.push(t0.elapsed());
        worst_position = worst_position.max((time - target).abs());
    }
    println!("tua: {} | lech vi tri toi da {:.0} ms", ms(&took), worst_position * 1000.0);

    e.seek(5.0)?;
    first_frame(&mut e)?;
    for (dir, label) in [(1, "toi"), (-1, "lui")] {
        let mut took = Vec::new();
        let mut wrong = 0;
        for _ in 0..6 {
            let before = e.shown;
            let t0 = Instant::now();
            e.step(dir)?;
            let (time, _) = first_frame(&mut e)?;
            took.push(t0.elapsed());
            if (time - before - dir as f64 / info.fps).abs() > 0.5 / info.fps {
                wrong += 1;
            }
        }
        println!("{label} tung khung: {} | sai buoc: {wrong}", ms(&took));
    }

    let t0 = Instant::now();
    e.play_segments(vec![(2.0, 4.0), (10.0, 12.0), (5.0, 7.0)])?;
    first_frame(&mut e)?;
    let started = Instant::now();
    let got = drive(&mut e, 20.0, |e, _| !e.playing && !e.waiting())?;
    let total = started.elapsed().as_secs_f64();
    let outside = got.iter().filter(|g| !((2.0..4.05).contains(&g.0) || (10.0..12.05).contains(&g.0) || (5.0..7.05).contains(&g.0))).count();
    println!("nhay 3 doan x 2s: phat het {total:.2}s (ly tuong 6.00) | khung lot ngoai doan: {outside} | khoang ho khi doi doan: {} | chuan bi mat {:.0} ms", ms(&e.switches), (started - t0).as_secs_f64() * 1000.0);
    println!("  {}", stats(&got.iter().map(|g| g.1).collect::<Vec<_>>()));

    e.set_speed(2.0)?;
    e.seek(1.0)?;
    first_frame(&mut e)?;
    e.set_playing(true)?;
    let wall = Instant::now();
    drive(&mut e, 10.0, |_, _| wall.elapsed().as_secs_f64() >= 3.0)?;
    println!("toc do 2x: 3s that -> video di {:.2}s (ly tuong 6.00)", e.clock() - 1.0);
    Ok(())
}
