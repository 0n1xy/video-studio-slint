// Kho hình (nhân vật, bối cảnh, đồ vật) vẽ bằng SVG và bộ vẽ một khung phim. Thêm thể loại = thêm hình vào đây.
use crate::film::{Part, Pose, Puppet, Slot, Sprite};
use crate::studio_model::{Film, Item, Kind, Scene};
use resvg::tiny_skia::{Color, Paint, Pixmap, Rect, Transform};
use resvg::usvg::Options;
use std::collections::HashMap;
use std::path::PathBuf;

const LINE: &str = "#3a2417";
pub const ACTOR_ASPECT: f32 = 200.0 / 340.0;

struct Look {
    id: &'static str,
    name: &'static str,
    skin: &'static str,
    robe: &'static str,
    trim: &'static str,
    legs: &'static str,
    hat: u8,
}

macro_rules! looks {
    ($(($id:literal, $name:literal, $skin:literal, $robe:literal, $trim:literal, $legs:literal, $hat:literal)),* $(,)?) => {
        const LOOKS: &[Look] = &[$(Look { id: $id, name: $name, skin: $skin, robe: $robe, trim: $trim, legs: $legs, hat: $hat }),*];
    };
}
looks!(
    ("co-giao", "Cô giáo", "#f4c9a4", "#2e8b6a", "#e8d9a8", "#39414f", 4),
    ("thay-giao", "Thầy giáo", "#eab48a", "#3d5a80", "#c9a15c", "#33302c", 2),
    ("hoc-sinh-nam", "Học sinh nam", "#f2c39b", "#f2f2ee", "#2f4a73", "#2f3f5c", 6),
    ("hoc-sinh-nu", "Học sinh nữ", "#f6cdaa", "#e9869a", "#fbf1d8", "#4a3d55", 3),
    ("ong-cu", "Ông cụ", "#e8b58c", "#7a6a55", "#cdbb92", "#4b3b2c", 5),
    ("anh-nong-dan", "Nông dân", "#d99f72", "#7a4e2c", "#c9a15c", "#4b3222", 7),
    ("nho-si", "Nho sĩ", "#f0bd93", "#2f4a73", "#1f2f4a", "#38302c", 0),
    ("linh", "Người lính", "#eab48a", "#5d6c70", "#a63a2c", "#6a2a22", 1),
);

/// (mã, tên, ngang, cao, SVG)
const PROPS: &[(&str, &str, f32, f32, &str)] = &[
    ("sach", "Chồng sách", 160.0, 120.0, r##"<g stroke="#3a2417" stroke-width="5"><rect x="12" y="78" width="136" height="34" rx="5" fill="#b8453a"/><rect x="24" y="46" width="122" height="32" rx="5" fill="#2f6f8f"/><rect x="18" y="18" width="112" height="28" rx="5" fill="#d8a23a"/></g><path d="M34 90 h96 M44 58 h80" stroke="#fff4d8" stroke-width="5"/>"##),
    ("bang", "Bảng đen", 320.0, 240.0, r##"<rect x="40" y="170" width="14" height="66" fill="#7a5328"/><rect x="266" y="170" width="14" height="66" fill="#7a5328"/><rect x="6" y="6" width="308" height="178" rx="8" fill="#2f5d46" stroke="#8a5f2c" stroke-width="12"/><path d="M40 60 h150 M40 96 h210 M40 132 h110" stroke="#eef6e8" stroke-width="8" stroke-linecap="round" opacity="0.75"/>"##),
    ("ban", "Cái bàn", 300.0, 150.0, r##"<g stroke="#3a2417" stroke-width="6"><rect x="30" y="40" width="26" height="104" fill="#8a5f2c"/><rect x="244" y="40" width="26" height="104" fill="#8a5f2c"/><rect x="6" y="20" width="288" height="34" rx="8" fill="#b98a4a"/></g>"##),
    ("gio", "Cái giỏ", 160.0, 140.0, r##"<path d="M10 40 h140 l-18 90 h-104 z" fill="#c4914d" stroke="#4a2f1d" stroke-width="5"/><path d="M16 66 h128 M22 92 h116 M28 116 h104 M45 40 l8 90 M80 40 v90 M115 40 l-8 90" stroke="#7a5328" stroke-width="4"/><ellipse cx="80" cy="40" rx="72" ry="18" fill="#e3c27f" stroke="#4a2f1d" stroke-width="5"/>"##),
    ("co", "Lá cờ", 170.0, 300.0, r##"<rect x="8" y="0" width="12" height="300" fill="#6b4a2a" stroke="#3a2417" stroke-width="3"/><path d="M20 8 q70 -22 130 12 q-40 34 6 78 q-76 -26 -136 4 z" fill="#e8b92e" stroke="#7a2418" stroke-width="7"/><circle cx="78" cy="52" r="22" fill="none" stroke="#7a2418" stroke-width="7"/>"##),
    ("binh", "Bình gốm", 130.0, 160.0, r##"<path d="M42 10 h46 l-6 26 q44 26 36 70 q-6 44 -53 46 q-47 -2 -53 -46 q-8 -44 36 -70 z" fill="#a8603a" stroke="#3a2417" stroke-width="6"/><path d="M20 92 q45 22 90 0" stroke="#e8c58a" stroke-width="8" fill="none"/>"##),
    ("cay", "Cái cây", 240.0, 320.0, r##"<rect x="104" y="160" width="34" height="156" fill="#6b4a2a" stroke="#3a2417" stroke-width="6"/><g fill="#6f9a3c" stroke="#34451c" stroke-width="5"><circle cx="72" cy="150" r="56"/><circle cx="170" cy="150" r="56"/><circle cx="120" cy="92" r="72"/><circle cx="120" cy="164" r="52"/></g><g fill="#8fb552"><circle cx="96" cy="76" r="26"/><circle cx="162" cy="128" r="20"/></g>"##),
    ("hoa", "Chậu hoa", 140.0, 180.0, r##"<path d="M30 110 h80 l-12 62 h-56 z" fill="#c26a3d" stroke="#3a2417" stroke-width="5"/><path d="M70 110 v-50 M70 96 q-28 -4 -36 -34 M70 86 q28 -2 34 -30" stroke="#4f7a2a" stroke-width="7" fill="none"/><g fill="#f2708a" stroke="#7a2438" stroke-width="4"><circle cx="70" cy="48" r="22"/><circle cx="32" cy="58" r="16"/><circle cx="106" cy="52" r="16"/></g><circle cx="70" cy="48" r="8" fill="#ffd95a"/>"##),
    ("qua", "Hộp quà", 150.0, 150.0, r##"<g stroke="#3a2417" stroke-width="5"><rect x="18" y="62" width="114" height="82" rx="6" fill="#d9534a"/><rect x="10" y="44" width="130" height="30" rx="6" fill="#ec6a5e"/><rect x="64" y="44" width="22" height="100" fill="#f7d35c"/><path d="M75 44 q-48 -44 -42 -6 q8 16 42 6 q34 10 42 -6 q6 -38 -42 6 z" fill="#f7d35c"/></g>"##),
    ("may-tinh", "Máy tính", 220.0, 150.0, r##"<rect x="36" y="8" width="148" height="104" rx="10" fill="#2f3542" stroke="#171b24" stroke-width="5"/><rect x="48" y="20" width="124" height="80" fill="#bfe3f5"/><path d="M62 42 h70 M62 60 h96 M62 78 h50" stroke="#2f6f8f" stroke-width="7"/><path d="M12 138 l24 -26 h148 l24 26 z" fill="#aab3c2" stroke="#171b24" stroke-width="5"/>"##),
    ("sao", "Ngôi sao", 160.0, 160.0, r##"<path d="M80 8 l21 45 49 6 -36 34 9 49 -43 -24 -43 24 9 -49 -36 -34 49 -6 z" fill="#ffd84d" stroke="#b97b10" stroke-width="7" stroke-linejoin="round"/>"##),
    ("hoi", "Dấu hỏi", 120.0, 170.0, r##"<path d="M24 50 q4 -40 38 -40 q40 2 38 36 q-2 22 -26 34 q-16 10 -14 30" fill="none" stroke="#e8503a" stroke-width="24" stroke-linecap="round"/><circle cx="60" cy="150" r="15" fill="#e8503a"/>"##),
];

pub const BACKGROUNDS: &[(&str, &str)] = &[("lop-hoc", "Lớp học"), ("san-truong", "Sân trường"), ("cong-vien", "Công viên"), ("duong-pho", "Đường phố"), ("phong-khach", "Phòng khách"), ("thanh-co", "Thành cổ"), ("ban-dem", "Ban đêm"), ("don-gian", "Nền trơn")];

pub fn characters() -> impl Iterator<Item = (&'static str, &'static str)> {
    LOOKS.iter().map(|l| (l.id, l.name))
}

pub fn props() -> impl Iterator<Item = (&'static str, &'static str)> {
    PROPS.iter().map(|p| (p.0, p.1))
}

/// Ngang / cao của một đồ vật trong kho.
pub fn prop_aspect(id: &str) -> f32 {
    let p = PROPS.iter().find(|p| p.0 == id).unwrap_or(&PROPS[0]);
    p.2 / p.3
}

pub const EXPRESSIONS: &[(&str, &str)] = &[("thuong", "Bình thường"), ("vui", "Vui"), ("buon", "Buồn"), ("ngac-nhien", "Ngạc nhiên"), ("nghiem", "Nghiêm")];
pub const ACTIONS: &[(&str, &str)] = &[("wave", "Vẫy tay"), ("point", "Chỉ tay"), ("cheer", "Ăn mừng"), ("nod", "Gật đầu"), ("jump", "Nhảy lên"), ("walk", "Đi tới")];

fn puppet(look: &Look, o: &Options) -> Result<Puppet, String> {
    let Look { skin, robe, trim, legs, hat, .. } = look;
    let sprite = |body: &str, w: f32, h: f32| Sprite::new(body, w, h, o);
    let part = |slot, sprite, pivot, joint| Part { slot, sprite, pivot, joint };
    let leg = format!(r##"<rect x="6" y="4" width="26" height="82" rx="11" fill="{legs}" stroke="{LINE}" stroke-width="4"/><path d="M4 82 h32 q8 4 4 14 h-36 z" fill="#4a2f1d" stroke="{LINE}" stroke-width="4"/>"##);
    let arm = format!(r##"<path d="M8 8 q14 -10 26 2 l-2 72 q-12 8 -24 0 z" fill="{robe}" stroke="{LINE}" stroke-width="4"/><rect x="9" y="72" width="23" height="9" fill="{trim}"/><circle cx="20" cy="92" r="12" fill="{skin}" stroke="{LINE}" stroke-width="4"/>"##);
    let body = format!(r##"<path d="M26 6 h68 l22 118 q-56 18 -112 0 z" fill="{robe}" stroke="{LINE}" stroke-width="4"/><path d="M44 6 L72 62 L60 66 L36 12 z" fill="{trim}" stroke="{LINE}" stroke-width="3"/><rect x="16" y="68" width="88" height="13" fill="{trim}" stroke="{LINE}" stroke-width="3"/>"##);
    let (behind, top) = match hat {
        0 => ("", format!(r##"<path d="M22 62 q-4 -52 58 -54 q62 2 58 54 q-58 -18 -116 0 z" fill="#2f4562" stroke="{LINE}" stroke-width="4"/><circle cx="80" cy="12" r="13" fill="#2f4562" stroke="{LINE}" stroke-width="4"/>"##)),
        1 => ("", format!(r##"<path d="M20 66 q0 -56 60 -58 q60 2 60 58 z" fill="#8f979c" stroke="{LINE}" stroke-width="4"/><rect x="16" y="56" width="128" height="14" rx="6" fill="#6c7378" stroke="{LINE}" stroke-width="4"/><path d="M80 14 v-10" stroke="#b23a2c" stroke-width="9" stroke-linecap="round"/>"##)),
        2 => ("", format!(r##"<path d="M20 70 q-8 -60 60 -62 q70 0 62 66 q-22 -34 -48 -30 q-30 22 -74 26 z" fill="#2b1b12" stroke="{LINE}" stroke-width="4"/>"##)),
        3 => (r##"<path d="M22 70 q-24 60 6 76 h30 l-8 -60 z M138 70 q24 60 -6 76 h-30 l8 -60 z" fill="#3a2314" stroke="#3a2417" stroke-width="4"/>"##, format!(r##"<path d="M20 78 q-8 -68 60 -70 q70 0 62 72 q-26 -42 -60 -40 q-30 30 -62 38 z" fill="#3a2314" stroke="{LINE}" stroke-width="4"/>"##)),
        4 => ("", format!(r##"<circle cx="80" cy="20" r="18" fill="#2b1b12" stroke="{LINE}" stroke-width="4"/><path d="M20 76 q-8 -60 60 -52 q70 -8 62 52 q-30 -34 -62 -34 q-30 2 -60 34 z" fill="#2b1b12" stroke="{LINE}" stroke-width="4"/>"##)),
        5 => ("", format!(r##"<path d="M24 66 q4 -46 56 -46 q54 0 56 46 q-14 -22 -32 -18 q-24 10 -80 18 z" fill="#d9d6ce" stroke="{LINE}" stroke-width="4"/><path d="M52 118 q28 52 56 0 q-12 12 -28 8 q-16 4 -28 -8 z" fill="#e4e1d9" stroke="{LINE}" stroke-width="4"/>"##)),
        6 => ("", format!(r##"<path d="M24 60 q2 -46 56 -46 q54 0 56 46 z" fill="#d3382a" stroke="{LINE}" stroke-width="4"/><path d="M76 58 h72 q8 12 -10 14 l-62 -2 z" fill="#a92b20" stroke="{LINE}" stroke-width="4"/>"##)),
        _ => ("", format!(r##"<path d="M4 62 L80 6 L156 62 q-76 20 -152 0 z" fill="#d9b46a" stroke="{LINE}" stroke-width="4"/><path d="M80 8 L50 68 M80 8 L110 68 M80 8 V72" stroke="#9c7a3a" stroke-width="3"/>"##)),
    };
    let head = format!(r##"{behind}<circle cx="22" cy="86" r="13" fill="{skin}" stroke="{LINE}" stroke-width="4"/><circle cx="138" cy="86" r="13" fill="{skin}" stroke="{LINE}" stroke-width="4"/><ellipse cx="80" cy="82" rx="58" ry="56" fill="{skin}" stroke="{LINE}" stroke-width="4"/>{top}<path d="M80 86 q-6 14 4 15" stroke="{LINE}" stroke-width="3.5" fill="none" stroke-linecap="round"/><ellipse cx="42" cy="102" rx="11" ry="7" fill="#e8836f" opacity="0.5"/><ellipse cx="118" cy="102" rx="11" ry="7" fill="#e8836f" opacity="0.5"/>"##);
    let mut parts = vec![
        part(Slot::LegBack, sprite(&leg, 44.0, 102.0)?, (19.0, 8.0), (80.0, 238.0)),
        part(Slot::LegFront, sprite(&leg, 44.0, 102.0)?, (19.0, 8.0), (120.0, 238.0)),
        part(Slot::ArmBack, sprite(&arm, 42.0, 108.0)?, (21.0, 12.0), (64.0, 150.0)),
        part(Slot::Body, sprite(&body, 120.0, 140.0)?, (60.0, 6.0), (100.0, 134.0)),
        part(Slot::ArmFront, sprite(&arm, 42.0, 108.0)?, (21.0, 12.0), (138.0, 150.0)),
        part(Slot::Head, sprite(&head, 160.0, 150.0)?, (80.0, 136.0), (100.0, 146.0)),
        part(Slot::EyesOpen, sprite(r##"<circle cx="14" cy="12" r="8" fill="#1d120c"/><circle cx="58" cy="12" r="8" fill="#1d120c"/><circle cx="17" cy="9" r="2.6" fill="#fff"/><circle cx="61" cy="9" r="2.6" fill="#fff"/>"##, 72.0, 24.0)?, (36.0, 12.0), (100.0, 92.0)),
        part(Slot::EyesClosed, sprite(r##"<path d="M5 13 q9 6 18 0 M49 13 q9 6 18 0" stroke="#1d120c" stroke-width="4" fill="none" stroke-linecap="round"/>"##, 72.0, 24.0)?, (36.0, 12.0), (100.0, 92.0)),
    ];
    // lông mày theo nét mặt: thường, vui, buồn, ngạc nhiên, nghiêm
    let brows = ["M4 14 q12 -6 24 -1 M52 13 q12 -5 24 1", "M4 12 q12 -9 24 -2 M52 10 q12 -7 24 2", "M4 16 L28 7 M52 7 L76 16", "M4 6 q12 -8 24 -1 M52 5 q12 -7 24 1", "M4 8 L28 16 M52 16 L76 8"];
    for (i, d) in brows.iter().enumerate() {
        let body = format!(r##"<path d="{d}" stroke="{LINE}" stroke-width="5" fill="none" stroke-linecap="round"/>"##);
        parts.push(part(Slot::Brows(i as u8), sprite(&body, 80.0, 22.0)?, (40.0, 11.0), (100.0, 74.0)));
    }
    // miệng: 0 ngậm, 1 hé, 2 mở to, 3 mếu, 4 cười tươi
    let mouths = [
        r##"<path d="M12 15 q10 4 20 0" stroke="#5a2017" stroke-width="4" fill="none" stroke-linecap="round"/>"##,
        r##"<path d="M11 11 q11 14 22 0 z" fill="#6e241a" stroke="#3a2417" stroke-width="3"/>"##,
        r##"<ellipse cx="22" cy="15" rx="12" ry="12" fill="#6e241a" stroke="#3a2417" stroke-width="3"/><path d="M15 22 q7 -7 14 0 q-7 6 -14 0 z" fill="#e0766a"/>"##,
        r##"<path d="M10 20 q12 -12 24 0" stroke="#5a2017" stroke-width="4" fill="none" stroke-linecap="round"/>"##,
        r##"<path d="M7 9 q15 22 30 0 z" fill="#fff" stroke="#5a2017" stroke-width="3.5" stroke-linejoin="round"/>"##,
    ];
    for (i, m) in mouths.iter().enumerate() {
        parts.push(part(Slot::Mouth(i as u8), sprite(m, 44.0, 30.0)?, (22.0, 15.0), (100.0, 123.0)));
    }
    Ok(Puppet { size: (200.0, 340.0), neck: (100.0, 146.0), parts })
}

/// Bối cảnh 1920×1080.
fn background_svg(id: &str) -> String {
    let sky = |a: &str, b: &str| format!(r##"<defs><linearGradient id="troi" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient><radialGradient id="vien" r="0.75"><stop offset="0.62" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity="0.28"/></radialGradient></defs><rect width="1920" height="1080" fill="url(#troi)"/>"##);
    let floor = |y: i32, color: &str| format!(r##"<rect y="{y}" width="1920" height="{}" fill="{color}"/>"##, 1080 - y);
    let mut s;
    match id {
        "lop-hoc" => {
            s = sky("#f7ecd2", "#efdcb4");
            s += r##"<rect x="430" y="120" width="1060" height="520" rx="12" fill="#2f5d46" stroke="#9a6b32" stroke-width="22"/><path d="M520 250 h420 M520 340 h620 M520 430 h340" stroke="#e8f2e2" stroke-width="12" stroke-linecap="round" opacity="0.28"/>"##;
            for x in [60, 1580] {
                s += &format!(r##"<rect x="{x}" y="150" width="280" height="380" rx="10" fill="#bfe3f5" stroke="#8a5f2c" stroke-width="16"/><path d="M{} 150 v380 M{x} 340 h280" stroke="#8a5f2c" stroke-width="10"/>"##, x + 140);
            }
            s += &floor(760, "#c99a62");
            for i in 0..13 {
                s += &format!(r##"<path d="M{} 760 L{} 1080" stroke="#a87b47" stroke-width="4"/>"##, i * 160, i * 200 - 240);
            }
        }
        "san-truong" => {
            s = sky("#9fd4f2", "#e6f6ff");
            s += r##"<rect x="260" y="250" width="1400" height="490" fill="#f2c879" stroke="#8a5f2c" stroke-width="8"/><path d="M220 260 L960 90 L1700 260 z" fill="#c4553d" stroke="#7a2f20" stroke-width="8"/><rect x="880" y="520" width="160" height="220" fill="#7a4a28"/><circle cx="960" cy="200" r="42" fill="#fff" stroke="#7a2f20" stroke-width="8"/>"##;
            for row in 0..2 {
                for col in 0..8 {
                    if !(row == 1 && (col == 3 || col == 4)) {
                        s += &format!(r##"<rect x="{}" y="{}" width="110" height="120" rx="6" fill="#bfe3f5" stroke="#8a5f2c" stroke-width="7"/>"##, 320 + col * 166, 310 + row * 200);
                    }
                }
            }
            s += &floor(738, "#d9c39a");
            s += r##"<path d="M780 1080 L900 740 H1020 L1140 1080 z" fill="#c9ad7e"/>"##;
        }
        "cong-vien" => {
            s = sky("#a8dcf7", "#eefaff");
            s += r##"<g fill="#fff" opacity="0.9"><ellipse cx="330" cy="170" rx="150" ry="52"/><ellipse cx="430" cy="140" rx="100" ry="56"/><ellipse cx="1500" cy="230" rx="170" ry="48"/></g><path d="M0 640 Q420 420 900 620 T1920 560 V800 H0z" fill="#9cc766"/>"##;
            s += &floor(700, "#7fb548");
            for t in 0..6 {
                let x = 60 + t * 360;
                s += &format!(r##"<rect x="{}" y="520" width="30" height="200" fill="#7a5328"/><g fill="#5f9438" stroke="#33581c" stroke-width="4"><circle cx="{}" cy="500" r="72"/><circle cx="{}" cy="500" r="72"/><circle cx="{x}" cy="430" r="90"/></g>"##, x - 15, x - 55, x + 55);
            }
            s += r##"<path d="M700 1080 Q900 850 1000 740 H1060 Q1180 880 1320 1080 z" fill="#e2cf9f"/>"##;
        }
        "duong-pho" => {
            s = sky("#bfe0f5", "#f3fbff");
            for (i, color) in ["#e8a06a", "#f2d479", "#9ecbb5", "#d98f8f", "#b7b0dc", "#f0b779"].iter().enumerate() {
                let x = i as i32 * 320;
                let top = 230 + (i as i32 % 3) * 70;
                s += &format!(r##"<rect x="{x}" y="{top}" width="320" height="{}" fill="{color}" stroke="#5b4630" stroke-width="6"/>"##, 760 - top);
                for k in 0..6 {
                    s += &format!(r##"<rect x="{}" y="{}" width="82" height="92" rx="5" fill="#cfeaf7" stroke="#5b4630" stroke-width="5"/>"##, x + 40 + (k % 2) * 150, top + 50 + (k / 2) * 130);
                }
            }
            s += &floor(750, "#cfc6b4");
            s += r##"<rect y="860" width="1920" height="220" fill="#6d7078"/>"##;
            for i in 0..10 {
                s += &format!(r##"<rect x="{}" y="962" width="110" height="16" fill="#f4e7a1"/>"##, i * 200 + 30);
            }
        }
        "phong-khach" => {
            s = sky("#f5dcc4", "#eecbb0");
            s += r##"<rect x="150" y="190" width="330" height="300" rx="10" fill="#bfe3f5" stroke="#fff4e0" stroke-width="22"/><rect x="1450" y="170" width="300" height="220" rx="8" fill="#fdf6e8" stroke="#8a5f2c" stroke-width="16"/><path d="M1480 360 l80 -90 60 60 50 -40 50 70 z" fill="#7fb548"/><rect x="560" y="470" width="800" height="250" rx="60" fill="#b8574a" stroke="#5a2a20" stroke-width="8"/><rect x="520" y="580" width="880" height="170" rx="50" fill="#cc6a5a" stroke="#5a2a20" stroke-width="8"/>"##;
            s += &floor(760, "#b9885a");
            s += r##"<ellipse cx="960" cy="920" rx="720" ry="110" fill="#e8d3a8" opacity="0.85"/>"##;
        }
        "thanh-co" => {
            s = sky("#f6c889", "#fbe6bd");
            s += r##"<path d="M0 470 L280 250 L520 430 L760 210 L1060 450 L1400 230 L1660 400 L1920 280 V620 H0z" fill="#a8946c" opacity="0.7"/><rect y="400" width="1920" height="300" fill="#b3905f" stroke="#4a331f" stroke-width="6"/>"##;
            for row in 0..7 {
                for col in 0..22 {
                    let x = col * 96 - if row % 2 == 0 { 0 } else { 48 };
                    let shade = ["#b99663", "#aa8756", "#c2a06c"][(row * 5 + col * 3) as usize % 3];
                    s += &format!(r##"<rect x="{x}" y="{}" width="92" height="38" rx="5" fill="{shade}" stroke="#6b4c2c" stroke-width="2.5"/>"##, 404 + row * 42);
                }
            }
            for i in 0..21 {
                s += &format!(r##"<rect x="{}" y="368" width="58" height="36" fill="#b3905f" stroke="#4a331f" stroke-width="5"/>"##, i * 96 + 10);
            }
            s += &floor(690, "#ab7f45");
            for i in 0..90 {
                s += &format!(r##"<path d="M{} {} q6 -16 10 0 q6 -20 12 0" stroke="#7c6b2e" stroke-width="3" fill="none"/>"##, (i * 137) % 1920, 720 + (i * 89) % 340);
            }
        }
        "ban-dem" => {
            s = sky("#101a3a", "#2c3a66");
            for i in 0..110 {
                s += &format!(r##"<circle cx="{}" cy="{}" r="{}" fill="#fff" opacity="0.8"/>"##, (i * 173) % 1920, (i * 97) % 560, 2 + i % 3);
            }
            s += r##"<circle cx="1580" cy="190" r="82" fill="#fdf2c0"/><path d="M0 700 Q480 540 960 690 T1920 650 V1080 H0z" fill="#1d3326"/>"##;
            s += &floor(780, "#223b2a");
        }
        _ => {
            s = sky("#e6f6ee", "#cfeadd");
            s += r##"<circle cx="260" cy="900" r="340" fill="#fff" opacity="0.35"/><circle cx="1700" cy="160" r="260" fill="#fff" opacity="0.35"/>"##;
            s += &floor(860, "#bfe0cf");
        }
    }
    s + r##"<rect width="1920" height="1080" fill="url(#vien)"/>"##
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Chia chữ thành các dòng không quá `limit` ký tự (từ dài hơn thì đứng riêng một dòng).
pub fn wrap(text: &str, limit: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= limit => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// Độ mở miệng theo từng 1/30 giây của một lời thoại đã tạo tiếng.
pub type Mouths = HashMap<u32, Vec<f32>>;

pub struct Renderer {
    options: Options<'static>,
    /// thư mục dự án, để tìm ảnh chèn vào phim
    project: PathBuf,
    puppets: HashMap<String, Puppet>,
    props: HashMap<String, Sprite>,
    backdrops: HashMap<(String, u32, u32), Pixmap>,
    labels: HashMap<String, (Sprite, f32, f32)>,
    photos: HashMap<String, Option<Sprite>>,
}

impl Renderer {
    pub fn new(project: PathBuf) -> Result<Renderer, String> {
        let mut options = Options { resources_dir: Some(project.clone()), font_family: "Segoe UI".into(), ..Default::default() };
        // shortcut: dùng font có sẵn của Windows; khi đóng gói sẽ kèm font riêng theo app
        for file in ["segoeui.ttf", "segoeuib.ttf"] {
            let data = std::fs::read(PathBuf::from("C:/Windows/Fonts").join(file)).map_err(|x| format!("Không đọc được font {file}: {x}"))?;
            options.fontdb_mut().load_font_data(data);
        }
        Ok(Renderer { options, project, puppets: HashMap::new(), props: HashMap::new(), backdrops: HashMap::new(), labels: HashMap::new(), photos: HashMap::new() })
    }

    fn puppet(&mut self, id: &str) -> Option<&Puppet> {
        if !self.puppets.contains_key(id) {
            let look = LOOKS.iter().find(|l| l.id == id).unwrap_or(&LOOKS[0]);
            let made = puppet(look, &self.options).ok()?;
            self.puppets.insert(id.to_string(), made);
        }
        self.puppets.get(id)
    }

    fn prop(&mut self, id: &str) -> Option<(&Sprite, f32, f32)> {
        let (key, _, w, h, svg) = PROPS.iter().find(|p| p.0 == id).unwrap_or(&PROPS[0]);
        if !self.props.contains_key(*key) {
            let made = Sprite::new(svg, *w, *h, &self.options).ok()?;
            self.props.insert((*key).to_string(), made);
        }
        Some((self.props.get(*key)?, *w, *h))
    }

    /// Chữ viền, tự xuống dòng, căn giữa. Trả về (hình, ngang, cao).
    fn label(&mut self, text: &str, size: f32, fill: &str, stroke: &str, max_width: f32) -> Option<&(Sprite, f32, f32)> {
        let color = |c: &str, fallback: &'static str| if c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit()) { c.to_string() } else { fallback.to_string() };
        let (fill, stroke) = (color(fill, "#d3382a"), color(stroke, "#fff8e6"));
        let key = format!("{size:.1}|{fill}|{stroke}|{max_width:.0}|{text}");
        if !self.labels.contains_key(&key) {
            let lines = wrap(text, ((max_width / (size * 0.54)) as usize).max(6));
            let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1) as f32;
            let width = (longest * size * 0.66 + size).min(max_width * 1.12);
            let height = lines.len().max(1) as f32 * size * 1.25 + size * 0.3;
            let spans: String = lines.iter().enumerate().map(|(i, l)| format!(r##"<text x="{}" y="{}" text-anchor="middle" font-family="Segoe UI" font-weight="700" font-size="{size}" fill="{fill}" stroke="{stroke}" stroke-width="{}" stroke-linejoin="round" paint-order="stroke">{}</text>"##, width / 2.0, size * (1.05 + 1.25 * i as f32), size * 0.17, escape(l))).collect();
            let sprite = Sprite::new(&spans, width.max(1.0), height, &self.options).ok()?;
            // đừng để bộ đệm phình mãi khi người dùng gõ từng chữ
            if self.labels.len() > 400 {
                self.labels.clear();
            }
            self.labels.insert(key.clone(), (sprite, width, height));
        }
        self.labels.get(&key)
    }

    fn photo(&mut self, asset: &str, caption: &str) -> Option<&Sprite> {
        let key = format!("{asset}|{caption}");
        if !self.photos.contains_key(&key) {
            // chỉ nhận ảnh nằm trong dự án (file phim có thể do người khác viết)
            let inside = crate::library::safe_join(&self.project, asset).ok().filter(|p| p.is_file()).is_some();
            let picture = if inside {
                format!(r##"<image x="22" y="22" width="456" height="342" href="{}" preserveAspectRatio="xMidYMid slice"/>"##, escape(asset))
            } else {
                r##"<rect x="22" y="22" width="456" height="342" fill="#d8d2c4"/><text x="250" y="205" text-anchor="middle" font-family="Segoe UI" font-size="30" fill="#6b6252">Chưa chọn ảnh</text>"##.to_string()
            };
            let body = format!(r##"<rect x="12" y="14" width="500" height="470" fill="#000" opacity="0.25"/><rect width="500" height="470" fill="#fbf6ea" stroke="#5b4630" stroke-width="3"/>{picture}<text x="250" y="424" text-anchor="middle" font-family="Segoe UI" font-weight="700" font-size="32" fill="#2b1b12">{}</text>"##, escape(caption));
            let sprite = Sprite::new(&body, 520.0, 490.0, &self.options).ok();
            if self.photos.len() > 60 {
                self.photos.clear();
            }
            self.photos.insert(key.clone(), sprite);
        }
        self.photos.get(&key)?.as_ref()
    }

    /// Bối cảnh vẽ sẵn một lần cho mỗi cỡ khung (phủ kín, cắt phần thừa).
    fn backdrop(&mut self, id: &str, w: u32, h: u32) -> Option<&Pixmap> {
        let key = (id.to_string(), w, h);
        if !self.backdrops.contains_key(&key) {
            let sprite = Sprite::new(&background_svg(id), 1920.0, 1080.0, &self.options).ok()?;
            let mut p = Pixmap::new(w, h)?;
            p.fill(Color::from_rgba8(20, 20, 24, 255));
            let s = (w as f32 / 1920.0).max(h as f32 / 1080.0);
            sprite.draw(&mut p, Transform::from_translate((w as f32 - 1920.0 * s) / 2.0, h as f32 - 1080.0 * s).pre_scale(s, s));
            if self.backdrops.len() > 24 {
                self.backdrops.clear();
            }
            self.backdrops.insert(key.clone(), p);
        }
        self.backdrops.get(&key)
    }

    /// Ngang / cao của hình trên khung, dùng cho việc bấm và kéo.
    pub fn aspect(&mut self, item: &Item, w: f32, h: f32) -> f32 {
        match item.kind {
            Kind::Actor => ACTOR_ASPECT,
            Kind::Prop => self.prop(&item.asset).map_or(1.0, |(_, pw, ph)| pw / ph),
            Kind::Photo => 500.0 / 470.0,
            _ => {
                let size = item.scale * h;
                self.label(&item.text, size, &item.color, "#fff8e6", w * 0.9).map_or(4.0, |(_, lw, _)| lw / (size * 1.4).max(1.0))
            }
        }
    }

    /// Vẽ cảnh `scene` tại giây `t` (tính từ đầu cảnh) vào khung `out`.
    pub fn draw(&mut self, film: &Film, scene: usize, t: f64, mouths: &Mouths, out: &mut Pixmap) {
        let Some(scene) = film.scenes.get(scene) else { return };
        let (w, h) = (out.width(), out.height());
        match self.backdrop(&scene.background, w, h) {
            Some(b) => out.data_mut().copy_from_slice(b.data()),
            None => out.fill(Color::BLACK),
        }
        let (wf, hf) = (w as f32, h as f32);
        let active = |i: &&Item| t >= i.start - 1e-6 && t <= i.start + i.dur + 1e-6;

        // đồ vật và nhân vật xếp theo chiều sâu: ai đứng thấp hơn thì ở trước
        let mut stage: Vec<&Item> = scene.items.iter().filter(|i| i.kind == Kind::Actor || (i.kind == Kind::Prop && active(i))).collect();
        stage.sort_by(|a, b| a.y.total_cmp(&b.y));
        for item in stage {
            if item.kind == Kind::Prop {
                let height = item.scale * hf;
                if let Some((sprite, _, ph)) = self.prop(&item.asset) {
                    let s = height / ph;
                    let pw = height * PROPS.iter().find(|p| p.0 == item.asset).map_or(PROPS[0].2 / PROPS[0].3, |p| p.2 / p.3);
                    sprite.draw(out, Transform::from_translate(item.x * wf - pw / 2.0, item.y * hf - height).pre_scale(if item.flip { -s } else { s }, s).pre_translate(if item.flip { -pw / s } else { 0.0 }, 0.0));
                }
                continue;
            }
            let (pose, x, lift) = act(scene, item, t, mouths);
            let height = item.scale * hf;
            if let Some(p) = self.puppet(&item.asset) {
                p.draw(out, (x * wf, item.y * hf - lift * hf), height, item.flip, &pose);
            }
        }

        for item in scene.items.iter().filter(|i| i.kind == Kind::Photo).filter(active) {
            let s = item.scale * hf / 470.0;
            let pop = (((t - item.start) * 4.0) as f32).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - pop) * (1.0 - pop);
            let (cx, cy) = (item.x * wf, item.y * hf - (1.0 - ease) * hf * 0.5);
            if let Some(sprite) = self.photo(&item.asset, &item.text) {
                sprite.draw(out, Transform::from_translate(cx, cy).pre_rotate(3.0).pre_scale(s, s).pre_translate(-250.0, -235.0));
            }
        }

        for item in scene.items.iter().filter(|i| i.kind == Kind::Text).filter(active) {
            let size = item.scale * hf;
            let pop = (((t - item.start) * 5.0) as f32).clamp(0.0, 1.0);
            let zoom = 0.6 + 0.4 * pop + (pop * std::f32::consts::PI).sin() * 0.12;
            let (cx, cy) = (item.x * wf, item.y * hf);
            let color = item.color.clone();
            if let Some((sprite, lw, lh)) = self.label(&item.text, size, &color, "#fff8e6", wf * 0.9) {
                sprite.draw(out, Transform::from_translate(cx, cy).pre_scale(zoom, zoom).pre_translate(-lw / 2.0, -lh / 2.0));
            }
        }

        if film.subtitles {
            if let Some(line) = scene.items.iter().filter(|i| i.kind == Kind::Line).find(active) {
                let size = hf.min(wf) * 0.048;
                if let Some((sprite, lw, lh)) = self.label(&crate::studio_media::shown_text(&line.text), size, "#fff7df", "#24140c", wf * 0.88) {
                    // khung dọc chừa phần dưới cho nút và chú thích của TikTok
                    let bottom = if h > w { hf * 0.8 } else { hf * 0.975 };
                    sprite.draw(out, Transform::from_translate((wf - lw) / 2.0, bottom - lh));
                }
            }
        }
    }

    /// Ảnh nhỏ của một hình trong kho, trên nền trong suốt.
    pub fn icon(&mut self, kind: Kind, id: &str, side: u32) -> Option<Pixmap> {
        let mut out = Pixmap::new(side, side)?;
        let s = side as f32;
        match kind {
            Kind::Actor => self.puppet(id)?.draw(&mut out, (s / 2.0, s * 1.38), s * 1.36, false, &Pose { brows: 1, mouth: 4, ..Default::default() }),
            Kind::Prop => {
                let (sprite, w, h) = self.prop(id)?;
                let k = (s * 0.92 / w).min(s * 0.92 / h);
                sprite.draw(&mut out, Transform::from_translate((s - w * k) / 2.0, (s - h * k) / 2.0).pre_scale(k, k));
            }
            _ => return None,
        }
        Some(out)
    }

    /// Đường viền chọn quanh một mục trên khung xem.
    pub fn highlight(&mut self, item: &Item, out: &mut Pixmap) {
        let (w, h) = (out.width() as f32, out.height() as f32);
        let aspect = self.aspect(item, w, h);
        let (x0, y0, x1, y1) = crate::studio_model::bounds(item, aspect, w, h);
        let mut paint = Paint::default();
        paint.set_color_rgba8(255, 200, 40, 255);
        let t = (h / 270.0).max(2.0);
        for (x, y, rw, rh) in [(x0, y0, x1 - x0, t), (x0, y1 - t, x1 - x0, t), (x0, y0, t, y1 - y0), (x1 - t, y0, t, y1 - y0)] {
            if let Some(r) = Rect::from_xywh(x, y, rw.max(1.0), rh.max(1.0)) {
                out.fill_rect(r, &paint, Transform::identity(), None);
            }
        }
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            if let Some(r) = Rect::from_xywh(x - 2.5 * t, y - 2.5 * t, 5.0 * t, 5.0 * t) {
                out.fill_rect(r, &paint, Transform::identity(), None);
            }
        }
    }
}

/// Tư thế của một nhân vật tại giây `t`: (tư thế, vị trí ngang 0..1, độ nhấc khỏi đất theo chiều cao khung).
pub fn act(scene: &Scene, actor: &Item, t: f64, mouths: &Mouths) -> (Pose, f32, f32) {
    let brows = EXPRESSIONS.iter().position(|e| e.0 == actor.expression).unwrap_or(0) as u8;
    let rest = [0, 4, 3, 2, 0][brows as usize];
    let phase = t as f32 * 2.4 + actor.id as f32 * 1.7;
    let mut pose = Pose { arm_front: phase.sin() * 4.0, arm_back: 5.0 + (phase * 0.8).sin() * 4.0, head: (phase * 0.6).sin() * 2.0, bob: (phase * 1.3).sin() * 2.5, mouth: rest, brows, blink: ((t * 30.0) as u64 + actor.id as u64 * 23) % 95 < 4, legs: 0.0 };
    let (mut x, mut lift) = (actor.x, 0.0);

    let mut actions: Vec<&Item> = scene.items.iter().filter(|i| i.kind == Kind::Action && i.actor == actor.id).collect();
    actions.sort_by(|a, b| a.start.total_cmp(&b.start));
    for a in actions {
        if t < a.start {
            continue;
        }
        let through = ((t - a.start) / a.dur.max(0.01)) as f32;
        if a.action == "walk" {
            // đi xong thì đứng lại ở đích
            let k = through.min(1.0);
            x += (a.to_x - x) * k;
            if through < 1.0 {
                let step = (t as f32 * 10.0).sin();
                pose.legs = step * 20.0;
                pose.arm_front = step * 26.0;
                pose.arm_back = -step * 26.0;
                pose.bob = -step.abs() * 6.0;
            }
            continue;
        }
        if through > 1.0 {
            continue;
        }
        // vào và ra động tác từ từ cho khỏi giật
        let ease = (through * 5.0).min((1.0 - through) * 5.0).clamp(0.0, 1.0);
        let swing = (t as f32 * 11.0).sin();
        match a.action.as_str() {
            "wave" => pose.arm_front = (-140.0 + swing * 20.0) * ease,
            "point" => pose.arm_front = -88.0 * ease,
            "cheer" => {
                pose.arm_front = (-150.0 + swing * 12.0) * ease;
                pose.arm_back = (150.0 - swing * 12.0) * ease;
                pose.mouth = 4;
            }
            "nod" => pose.head = (t as f32 * 9.0).sin() * 9.0 * ease,
            "jump" => {
                lift = (through * std::f32::consts::PI * 2.0).sin().abs() * 0.07;
                pose.legs = 8.0 * ease;
            }
            _ => {}
        }
    }

    if let Some(line) = scene.items.iter().find(|i| i.kind == Kind::Line && i.actor == actor.id && t >= i.start && t <= i.start + i.dur) {
        let into = t - line.start;
        pose.mouth = match mouths.get(&line.id) {
            Some(track) => {
                let level = track.get((into * 30.0) as usize).copied().unwrap_or(0.0);
                if level > 0.5 { 2 } else if level > 0.15 { 1 } else { 0 }
            }
            None => [0, 1, 2, 1, 2, 0, 1, 0][(into * 11.0) as usize % 8],
        };
        pose.head += (t as f32 * 3.1).sin() * 3.0;
    }
    (pose, x, lift)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio_model::sample;

    #[test]
    fn moi_hinh_trong_kho_deu_ve_duoc() {
        let mut r = Renderer::new(std::env::temp_dir()).unwrap();
        for (id, _) in characters() {
            let icon = r.icon(Kind::Actor, id, 64).unwrap_or_else(|| panic!("nhân vật {id}"));
            assert!(icon.pixels().iter().any(|p| p.alpha() > 0), "{id} trống");
        }
        for (id, _) in props() {
            let icon = r.icon(Kind::Prop, id, 64).unwrap_or_else(|| panic!("đồ vật {id}"));
            assert!(icon.pixels().iter().any(|p| p.alpha() > 0), "{id} trống");
        }
        for (id, _) in BACKGROUNDS {
            assert!(r.backdrop(id, 192, 108).is_some(), "bối cảnh {id}");
        }
        let mut frame = Pixmap::new(320, 180).unwrap();
        let film = sample();
        for scene in 0..film.scenes.len() {
            r.draw(&film, scene, 1.0, &Mouths::new(), &mut frame);
            assert!(frame.pixels().iter().all(|p| p.alpha() == 255), "khung phải đặc để xuất video");
        }
    }

    #[test]
    fn dong_tac_va_loi_thoai() {
        let mut film = sample();
        let teacher = film.scenes[0].items[0].id;
        let walk = Item { actor: teacher, action: "walk".into(), to_x: 0.8, start: 3.0, dur: 1.0, ..Item::new(Kind::Action) };
        film.add(0, walk);
        let scene = &film.scenes[0];
        let actor = &scene.items[0];
        let none = Mouths::new();
        let (waving, x, _) = act(scene, actor, 1.2, &none);
        assert!(waving.arm_front < -100.0 && (x - 0.3).abs() < 1e-6);
        let (mid, x_mid, _) = act(scene, actor, 3.5, &none);
        assert!(x_mid > 0.5 && x_mid < 0.6 && mid.legs != 0.0);
        let (after, x_end, _) = act(scene, actor, 4.8, &none);
        assert!((x_end - 0.8).abs() < 1e-6 && after.legs == 0.0);
        let line = scene.items.iter().find(|i| i.kind == Kind::Line).unwrap().id;
        let mouths: Mouths = [(line, vec![1.0; 200])].into();
        assert_eq!(act(scene, actor, 1.0, &mouths).0.mouth, 2);
        assert_eq!(act(scene, actor, 4.9, &mouths).0.mouth, 4, "hết lời thì về nét mặt vui");
    }

    #[test]
    fn chu_tu_xuong_dong() {
        assert_eq!(wrap("một hai ba bốn năm", 8), ["một hai", "ba bốn", "năm"]);
        assert_eq!(wrap("  ", 8), Vec::<String>::new());
        assert_eq!(wrap("sieudaisieudai a", 4), ["sieudaisieudai", "a"]);
    }
}
