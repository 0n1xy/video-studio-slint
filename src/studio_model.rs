// Phim hoạt hình dưới dạng dữ liệu (không gắn thể loại) và mọi thao tác sửa. Không đụng giao diện.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const MIN_SCENE: f64 = 0.5;
pub const MIN_ITEM: f64 = 0.2;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// nhân vật đứng trong cảnh suốt cảnh
    Actor,
    #[default]
    Text,
    /// lời thoại (đọc thành tiếng, hiện phụ đề)
    Line,
    /// động tác của một nhân vật
    Action,
    Prop,
    Photo,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Item {
    pub id: u32,
    pub kind: Kind,
    /// giây tính từ đầu cảnh
    pub start: f64,
    pub dur: f64,
    pub name: String,
    /// mã hình trong kho (nhân vật, đồ vật) hoặc đường dẫn ảnh trong dự án
    pub asset: String,
    pub text: String,
    /// nhân vật mà lời thoại / động tác này thuộc về (0 = người dẫn chuyện)
    pub actor: u32,
    /// vị trí theo tỉ lệ khung hình 0..1
    pub x: f32,
    pub y: f32,
    /// chiều cao (chữ: cỡ chữ) theo tỉ lệ chiều cao khung
    pub scale: f32,
    pub flip: bool,
    pub expression: String,
    pub action: String,
    /// đích của động tác đi bộ
    pub to_x: f32,
    pub color: String,
    /// giọng riêng; rỗng = giọng chung của phim
    pub voice: String,
    /// file tiếng đã tạo cho lời thoại, tính từ thư mục films/
    pub audio: String,
}

impl Default for Item {
    fn default() -> Self {
        Item { id: 0, kind: Kind::Text, start: 0.0, dur: 3.0, name: String::new(), asset: String::new(), text: String::new(), actor: 0, x: 0.5, y: 0.5, scale: 0.07, flip: false, expression: "vui".into(), action: "wave".into(), to_x: 0.5, color: "#d3382a".into(), voice: String::new(), audio: String::new() }
    }
}

impl Item {
    pub fn new(kind: Kind) -> Item {
        let base = Item { kind, ..Default::default() };
        match kind {
            Kind::Actor => Item { y: 0.93, scale: 0.55, dur: 5.0, ..base },
            Kind::Prop => Item { y: 0.9, scale: 0.22, dur: 5.0, ..base },
            Kind::Photo => Item { x: 0.78, y: 0.36, scale: 0.46, dur: 4.0, ..base },
            Kind::Text => Item { y: 0.12, text: "Tiêu đề".into(), ..base },
            Kind::Line => Item { text: "Lời thoại mới".into(), dur: 2.5, ..base },
            Kind::Action => Item { dur: 1.5, ..base },
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Scene {
    pub name: String,
    pub duration: f64,
    pub background: String,
    pub items: Vec<Item>,
}

impl Default for Scene {
    fn default() -> Self {
        Scene { name: "Cảnh mới".into(), duration: 5.0, background: "lop-hoc".into(), items: Vec::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Film {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub voice: String,
    pub subtitles: bool,
    pub notes: String,
    /// dự án chứa phim, để gom nhóm danh sách (rỗng = chưa phân)
    pub project: String,
    pub next_id: u32,
    pub scenes: Vec<Scene>,
}

impl Default for Film {
    fn default() -> Self {
        Film { title: "Phim mới".into(), width: 1920, height: 1080, voice: "Ngọc Linh".into(), subtitles: true, notes: String::new(), project: String::new(), next_id: 1, scenes: vec![Scene::default()] }
    }
}

fn finite(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

impl Film {
    /// Đọc file phim (người hoặc Claude viết) rồi sửa mọi giá trị sai để phần còn lại khỏi phải kiểm tra.
    pub fn parse(text: &str) -> Result<Film, String> {
        let mut film: Film = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|x| format!("File phim lỗi: {x}"))?;
        film.sanitize();
        Ok(film)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn sanitize(&mut self) {
        if !matches!((self.width, self.height), (1920, 1080) | (1080, 1920)) {
            (self.width, self.height) = if self.height > self.width { (1080, 1920) } else { (1920, 1080) };
        }
        if self.scenes.is_empty() {
            self.scenes.push(Scene::default());
        }
        let highest = self.scenes.iter().flat_map(|s| &s.items).map(|i| i.id).max().unwrap_or(0);
        let mut next = self.next_id.max(highest.saturating_add(1)).max(1);
        let mut seen = std::collections::HashSet::new();
        for scene in &mut self.scenes {
            scene.duration = finite(scene.duration, 5.0).clamp(MIN_SCENE, 600.0);
            for item in &mut scene.items {
                if item.id == 0 || !seen.insert(item.id) {
                    item.id = next;
                    seen.insert(next);
                    next += 1;
                }
                if item.kind == Kind::Actor {
                    (item.start, item.dur) = (0.0, scene.duration);
                }
                item.start = finite(item.start, 0.0).clamp(0.0, scene.duration - MIN_ITEM);
                item.dur = finite(item.dur, 1.0).clamp(MIN_ITEM, scene.duration - item.start);
                for v in [&mut item.x, &mut item.y, &mut item.to_x] {
                    *v = if v.is_finite() { v.clamp(-0.5, 1.5) } else { 0.5 };
                }
                item.scale = if item.scale.is_finite() { item.scale.clamp(0.02, 2.0) } else { 0.2 };
            }
        }
        self.next_id = next;
    }

    pub fn total(&self) -> f64 {
        self.scenes.iter().map(|s| s.duration).sum()
    }

    pub fn scene_start(&self, index: usize) -> f64 {
        self.scenes.iter().take(index).map(|s| s.duration).sum()
    }

    /// Thời điểm chung -> (cảnh, giây trong cảnh). Quá cuối thì đứng ở cuối cảnh cuối.
    pub fn scene_at(&self, t: f64) -> (usize, f64) {
        let mut left = t.max(0.0);
        for (i, s) in self.scenes.iter().enumerate() {
            if left < s.duration - 1e-9 || i + 1 == self.scenes.len() {
                return (i, left.min(s.duration));
            }
            left -= s.duration;
        }
        (0, 0.0)
    }

    pub fn find(&self, id: u32) -> Option<(usize, usize)> {
        self.scenes.iter().enumerate().find_map(|(s, scene)| scene.items.iter().position(|i| i.id == id).map(|k| (s, k)))
    }

    pub fn item(&self, id: u32) -> Option<&Item> {
        let (s, k) = self.find(id)?;
        Some(&self.scenes[s].items[k])
    }

    pub fn item_mut(&mut self, id: u32) -> Option<&mut Item> {
        let (s, k) = self.find(id)?;
        Some(&mut self.scenes[s].items[k])
    }

    fn fresh_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Thêm vào cảnh, tự giữ trong độ dài cảnh. Trả về id.
    pub fn add(&mut self, scene: usize, mut item: Item) -> u32 {
        let scene = scene.min(self.scenes.len() - 1);
        item.id = self.fresh_id();
        let length = self.scenes[scene].duration;
        if item.kind == Kind::Actor {
            (item.start, item.dur) = (0.0, length);
        }
        item.start = item.start.clamp(0.0, length - MIN_ITEM);
        item.dur = item.dur.clamp(MIN_ITEM, length - item.start);
        let id = item.id;
        self.scenes[scene].items.push(item);
        id
    }

    /// Xoá mục; xoá nhân vật thì xoá luôn động tác của nó, lời thoại chuyển về người dẫn chuyện.
    pub fn remove(&mut self, id: u32) {
        let Some((s, k)) = self.find(id) else { return };
        let gone = self.scenes[s].items.remove(k);
        if gone.kind == Kind::Actor {
            self.scenes[s].items.retain(|i| !(i.kind == Kind::Action && i.actor == id));
            self.scenes[s].items.iter_mut().filter(|i| i.actor == id).for_each(|i| i.actor = 0);
        }
    }

    /// Kéo trên timeline: đổi giờ bắt đầu, giữ nguyên độ dài.
    pub fn shift(&mut self, id: u32, delta: f64) {
        let Some((s, k)) = self.find(id) else { return };
        let length = self.scenes[s].duration;
        let item = &mut self.scenes[s].items[k];
        if item.kind != Kind::Actor {
            item.start = (item.start + delta).clamp(0.0, (length - item.dur).max(0.0));
        }
    }

    /// Kéo mép phải của một đoạn.
    pub fn stretch(&mut self, id: u32, delta: f64) {
        let Some((s, k)) = self.find(id) else { return };
        let length = self.scenes[s].duration;
        let item = &mut self.scenes[s].items[k];
        if item.kind != Kind::Actor {
            item.dur = (item.dur + delta).clamp(MIN_ITEM, length - item.start);
        }
    }

    /// Đổi độ dài cảnh: nhân vật dài theo cảnh, mục khác bị cắt cho vừa.
    pub fn set_scene_duration(&mut self, index: usize, duration: f64) {
        let Some(scene) = self.scenes.get_mut(index) else { return };
        scene.duration = finite(duration, scene.duration).clamp(MIN_SCENE, 600.0);
        let length = scene.duration;
        for item in &mut scene.items {
            if item.kind == Kind::Actor {
                item.dur = length;
            } else {
                item.start = item.start.min(length - MIN_ITEM);
                item.dur = item.dur.min(length - item.start);
            }
        }
    }

    pub fn duplicate_item(&mut self, id: u32) -> Option<u32> {
        let (s, k) = self.find(id)?;
        let mut copy = self.scenes[s].items[k].clone();
        if copy.kind == Kind::Actor {
            copy.x += 0.08;
        } else if copy.start + 2.0 * copy.dur <= self.scenes[s].duration {
            copy.start += copy.dur;
        } else {
            copy.x += 0.04;
        }
        copy.audio.clear();
        Some(self.add(s, copy))
    }

    /// Chép cả cảnh, cấp id mới và nối lại lời thoại / động tác với bản sao của nhân vật.
    fn clone_scene(&mut self, scene: &Scene) -> Scene {
        let mut copy = scene.clone();
        let mut ids = HashMap::new();
        for item in &mut copy.items {
            let id = self.fresh_id();
            ids.insert(item.id, id);
            item.id = id;
        }
        copy.items.iter_mut().for_each(|i| i.actor = ids.get(&i.actor).copied().unwrap_or(0));
        copy
    }

    /// Thêm cảnh trống sau cảnh `after`, giữ bối cảnh và nhân vật đang đứng.
    pub fn add_scene(&mut self, after: usize) -> usize {
        let at = after.min(self.scenes.len() - 1);
        let mut base = self.scenes[at].clone();
        base.items.retain(|i| i.kind == Kind::Actor);
        let mut scene = self.clone_scene(&base);
        scene.name = "Cảnh mới".into();
        self.scenes.insert(at + 1, scene);
        at + 1
    }

    pub fn duplicate_scene(&mut self, index: usize) -> usize {
        let at = index.min(self.scenes.len() - 1);
        let base = self.scenes[at].clone();
        let copy = self.clone_scene(&base);
        self.scenes.insert(at + 1, copy);
        at + 1
    }

    /// Phim luôn còn ít nhất một cảnh.
    pub fn delete_scene(&mut self, index: usize) -> bool {
        if self.scenes.len() <= 1 || index >= self.scenes.len() {
            return false;
        }
        self.scenes.remove(index);
        true
    }

    pub fn move_scene(&mut self, index: usize, dir: i32) -> Option<usize> {
        let to = index.checked_add_signed(dir as isize).filter(|t| *t < self.scenes.len() && index < self.scenes.len())?;
        self.scenes.swap(index, to);
        Some(to)
    }

    /// Tách cảnh tại thời điểm chung `t`. Mục vắt qua chỗ cắt có mặt ở cả hai nửa.
    pub fn split(&mut self, t: f64) -> bool {
        let (index, at) = self.scene_at(t);
        if at < MIN_SCENE || self.scenes[index].duration - at < MIN_SCENE {
            return false;
        }
        let whole = self.scenes[index].clone();
        let mut second = self.clone_scene(&whole);
        second.duration = whole.duration - at;
        let length = second.duration;
        second.items.retain_mut(|i| {
            let end = i.start + i.dur;
            if i.kind != Kind::Actor && end <= at + MIN_ITEM {
                return false;
            }
            // lời thoại bắt đầu trước chỗ cắt chỉ thuộc nửa đầu, kẻo bị đọc hai lần
            if i.kind == Kind::Line && i.start < at {
                return false;
            }
            i.start = (i.start - at).max(0.0);
            i.dur = if i.kind == Kind::Actor { length } else { (end - at - i.start).max(MIN_ITEM) };
            true
        });
        second.name = format!("{} (tiếp)", whole.name);
        let first = &mut self.scenes[index];
        first.items.retain(|i| i.kind == Kind::Actor || i.start < at - MIN_ITEM);
        self.scenes.insert(index + 1, second);
        self.set_scene_duration(index, at);
        true
    }
}

/// Hoàn tác / làm lại: lưu nguyên bản phim trước mỗi lần sửa.
#[derive(Default)]
pub struct History {
    undo: Vec<Film>,
    redo: Vec<Film>,
}

impl History {
    pub fn push(&mut self, before: Film) {
        self.undo.push(before);
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn undo(&mut self, film: &mut Film) -> bool {
        let Some(old) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(film, old));
        true
    }
    pub fn redo(&mut self, film: &mut Film) -> bool {
        let Some(new) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(film, new));
        true
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.undo.is_empty(), !self.redo.is_empty())
    }
}

/// Xếp các đoạn chồng giờ lên nhau vào nhiều hàng con. `spans` = (bắt đầu, kết thúc); trả về hàng của từng đoạn.
pub fn lanes(spans: &[(f64, f64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|&a, &b| spans[a].0.total_cmp(&spans[b].0));
    let mut ends: Vec<f64> = Vec::new();
    let mut out = vec![0; spans.len()];
    for i in order {
        let lane = ends.iter().position(|&e| spans[i].0 >= e - 1e-6).unwrap_or_else(|| {
            ends.push(0.0);
            ends.len() - 1
        });
        ends[lane] = spans[i].1;
        out[i] = lane;
    }
    out
}

/// Khung bao của một hình trên khung phim (điểm ảnh của cỡ `w`×`h`). Nhân vật và đồ vật neo ở giữa đáy,
/// chữ và ảnh neo ở giữa. `aspect` = ngang / cao của hình.
pub fn bounds(item: &Item, aspect: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    let height = match item.kind {
        Kind::Text => item.scale * h * 1.4,
        _ => item.scale * h,
    };
    let width = height * aspect;
    let (cx, cy) = (item.x * w, item.y * h);
    match item.kind {
        Kind::Actor | Kind::Prop => (cx - width / 2.0, cy - height, cx + width / 2.0, cy),
        _ => (cx - width / 2.0, cy - height / 2.0, cx + width / 2.0, cy + height / 2.0),
    }
}

/// Phim mẫu để mở app lên là thấy ngay cách dùng.
pub fn sample() -> Film {
    let mut film = Film { title: "4 cách nói cảm ơn".into(), scenes: Vec::new(), ..Default::default() };
    let lessons = [
        // tiếng Anh bọc trong <en>…</en> để giọng bản xứ đọc; phụ đề tự bỏ thẻ
        ("Mở đầu", "san-truong", "4 cách nói “cảm ơn”", "Bạn chỉ biết nói <en>thank you</en> thôi à?"),
        ("Cách 1", "lop-hoc", "Thanks a million", "Cách một: <en>Thanks a million</en>, nghĩa là cảm ơn rất nhiều."),
        ("Cách 2", "lop-hoc", "I really appreciate it", "Cách hai: <en>I really appreciate it</en>, mình rất cảm kích."),
        ("Cách 3", "cong-vien", "You're a lifesaver", "Cách ba: <en>You are a lifesaver</en>, bạn cứu mình rồi."),
        ("Lời kết", "san-truong", "Bạn thích cách nào?", "Bạn thích cách nào nhất? Viết ở bình luận nhé."),
    ];
    for (i, (name, background, title, line)) in lessons.iter().enumerate() {
        film.scenes.push(Scene { name: (*name).into(), duration: 5.0, background: (*background).into(), items: Vec::new() });
        let teacher = film.add(i, Item { name: "Cô Linh".into(), asset: "co-giao".into(), x: 0.3, ..Item::new(Kind::Actor) });
        let student = film.add(i, Item { name: "Bạn Nam".into(), asset: "hoc-sinh-nam".into(), x: 0.68, scale: 0.48, flip: true, ..Item::new(Kind::Actor) });
        film.add(i, Item { text: (*title).into(), start: 0.3, dur: 4.7, ..Item::new(Kind::Text) });
        film.add(i, Item { text: (*line).into(), actor: teacher, start: 0.5, dur: 4.0, ..Item::new(Kind::Line) });
        film.add(i, Item { actor: teacher, action: if i == 0 { "wave" } else { "point" }.into(), start: 0.4, dur: 2.0, ..Item::new(Kind::Action) });
        film.add(i, Item { actor: student, action: ["nod", "nod", "cheer", "jump", "wave"][i].into(), start: 2.6, dur: 1.6, ..Item::new(Kind::Action) });
    }
    film.add(1, Item { asset: "sach".into(), x: 0.5, ..Item::new(Kind::Prop) });
    film.add(3, Item { asset: "qua".into(), x: 0.5, ..Item::new(Kind::Prop) });
    film
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_file_sai_van_ra_phim_hop_le() {
        let film = Film::parse(r#"{"title":"x","width":5000,"scenes":[{"duration":-3,"items":[{"id":7,"kind":"actor","x":99},{"id":7,"kind":"text","start":100,"dur":100},{"kind":"line"}]}]}"#).unwrap();
        assert_eq!((film.width, film.height), (1920, 1080));
        let s = &film.scenes[0];
        assert_eq!(s.duration, MIN_SCENE);
        let ids: Vec<u32> = s.items.iter().map(|i| i.id).collect();
        assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), 3, "{ids:?}");
        assert!(s.items.iter().all(|i| i.start >= 0.0 && i.start + i.dur <= s.duration + 1e-9 && i.x <= 1.5));
        assert!(film.next_id > *ids.iter().max().unwrap());
        assert_eq!(Film::parse("{}").unwrap().scenes.len(), 1);
        assert!(Film::parse("{hong").is_err() && Film::parse(r#"{"scenes":[{"items":[{"kind":"la"}]}]}"#).is_err());
        let sample = sample();
        assert_eq!(Film::parse(&sample.to_json()).unwrap(), sample, "lưu rồi mở lại phải y nguyên");
    }

    #[test]
    fn sua_tren_timeline_va_canh() {
        let mut film = sample();
        assert_eq!(film.total(), 25.0);
        assert_eq!(film.scene_at(7.5), (1, 2.5));
        assert_eq!(film.scene_at(999.0), (4, 5.0));
        let actor = film.scenes[0].items[0].id;
        let title = film.scenes[0].items[2].id;
        film.shift(title, 100.0);
        assert!((film.item(title).unwrap().start - 0.3).abs() < 1e-9, "dài 4,7 trong cảnh 5 s thì chỉ dời được tới 0,3");
        film.stretch(title, -100.0);
        assert_eq!(film.item(title).unwrap().dur, MIN_ITEM);
        film.shift(actor, 2.0);
        assert_eq!(film.item(actor).unwrap().start, 0.0, "nhân vật luôn đứng suốt cảnh");
        film.set_scene_duration(0, 2.0);
        assert!(film.scenes[0].items.iter().all(|i| i.start + i.dur <= 2.0 + 1e-9));

        let copy = film.duplicate_scene(1);
        let (old, new) = (&film.scenes[1], &film.scenes[copy]);
        assert!(new.items.iter().all(|i| old.items.iter().all(|o| o.id != i.id)));
        let new_teacher = new.items[0].id;
        assert!(new.items.iter().filter(|i| i.kind == Kind::Line).all(|i| i.actor == new_teacher), "lời thoại theo nhân vật bản sao");

        film.remove(new_teacher);
        assert!(film.scenes[copy].items.iter().all(|i| i.actor != new_teacher));
        assert!(film.scenes[copy].items.iter().any(|i| i.kind == Kind::Line), "lời thoại được giữ lại");
        let n = film.scenes.len();
        assert!(film.delete_scene(copy) && film.scenes.len() == n - 1);
        assert_eq!(film.move_scene(0, -1), None);
        assert_eq!(film.move_scene(0, 1), Some(1));
        let mut one = Film::default();
        assert!(!one.delete_scene(0));
    }

    #[test]
    fn tach_canh_va_hoan_tac() {
        let mut film = sample();
        let before = film.clone();
        let mut history = History::default();
        assert!(!film.split(0.1) && !film.split(4.9), "sát mép thì không tách");
        history.push(before.clone());
        assert!(film.split(2.0));
        assert_eq!((film.scenes.len(), film.scenes[0].duration, film.scenes[1].duration), (6, 2.0, 3.0));
        assert!((film.total() - 25.0).abs() < 1e-9);
        let lines = |s: &Scene| s.items.iter().filter(|i| i.kind == Kind::Line).count();
        assert_eq!((lines(&film.scenes[0]), lines(&film.scenes[1])), (1, 0), "lời không bị nhân đôi");
        for s in &film.scenes[..2] {
            assert_eq!(s.items.iter().filter(|i| i.kind == Kind::Actor).count(), 2);
            assert!(s.items.iter().all(|i| i.start + i.dur <= s.duration + 1e-9 && (i.actor == 0 || s.items.iter().any(|a| a.id == i.actor))), "{s:?}");
        }
        assert!(history.undo(&mut film));
        assert_eq!(film, before);
        assert!(history.redo(&mut film) && film.scenes.len() == 6);
        assert!(!history.redo(&mut film));
    }

    #[test]
    fn xep_hang_va_khung_bao() {
        assert_eq!(lanes(&[(0.0, 2.0), (1.0, 3.0), (2.0, 4.0), (1.5, 1.8)]), [0, 1, 0, 2]);
        assert!(lanes(&[]).is_empty());
        let actor = Item { x: 0.5, y: 1.0, scale: 0.5, ..Item::new(Kind::Actor) };
        assert_eq!(bounds(&actor, 0.5, 1000.0, 800.0), (400.0, 400.0, 600.0, 800.0));
        let photo = Item { x: 0.5, y: 0.5, scale: 0.5, ..Item::new(Kind::Photo) };
        assert_eq!(bounds(&photo, 1.0, 1000.0, 800.0), (300.0, 200.0, 700.0, 600.0));
    }
}
