// Bộ vẽ hoạt hình: hình là SVG, đọc MỘT lần; mỗi khung chỉ dời / xoay / đổi bộ phận rồi vẽ lại.
// Không gắn với thể loại nào: nhân vật, bối cảnh, đồ vật đều là dữ liệu SVG đưa vào.
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

/// Một hình SVG đã đọc sẵn.
pub struct Sprite {
    tree: Tree,
}

impl Sprite {
    pub fn new(body: &str, width: f32, height: f32, options: &Options) -> Result<Sprite, String> {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{body}</svg>"#);
        Tree::from_str(&svg, options).map(|tree| Sprite { tree }).map_err(|x| format!("SVG lỗi: {x}"))
    }

    pub fn draw(&self, target: &mut Pixmap, at: Transform) {
        resvg::render(&self.tree, at, &mut target.as_mut());
    }
}

/// Bộ phận này cử động theo cái gì.
#[derive(Clone, Copy, PartialEq)]
pub enum Slot {
    Body,
    ArmBack,
    ArmFront,
    LegBack,
    LegFront,
    Head,
    EyesOpen,
    EyesClosed,
    /// 0 = ngậm, 1 = hé, 2 = mở to, 3 = mếu, 4 = cười
    Mouth(u8),
    /// lông mày theo nét mặt
    Brows(u8),
}

pub struct Part {
    pub slot: Slot,
    pub sprite: Sprite,
    /// điểm xoay trong toạ độ của chính hình này
    pub pivot: (f32, f32),
    /// điểm xoay đó nằm ở đâu trên nhân vật
    pub joint: (f32, f32),
}

/// Nhân vật ghép từ các bộ phận rời, vẽ theo đúng thứ tự trong danh sách.
pub struct Puppet {
    /// (ngang, cao) trong toạ độ nhân vật; chân chạm đáy, giữa chiều ngang
    pub size: (f32, f32),
    /// cổ: đầu, mắt, miệng nghiêng quanh điểm này
    pub neck: (f32, f32),
    pub parts: Vec<Part>,
}

#[derive(Clone, Copy, Default)]
pub struct Pose {
    /// góc xoay (độ)
    pub arm_back: f32,
    pub arm_front: f32,
    pub legs: f32,
    pub head: f32,
    /// nhún người (toạ độ nhân vật)
    pub bob: f32,
    pub mouth: u8,
    pub brows: u8,
    pub blink: bool,
}

impl Puppet {
    /// `feet` là điểm giữa hai chân trên khung hình, `height` là chiều cao mong muốn (điểm ảnh).
    pub fn draw(&self, target: &mut Pixmap, feet: (f32, f32), height: f32, flip: bool, pose: &Pose) {
        let scale = height / self.size.1;
        let base = Transform::from_translate(feet.0, feet.1)
            .pre_scale(if flip { -scale } else { scale }, scale)
            .pre_translate(-self.size.0 / 2.0, -self.size.1);
        for part in &self.parts {
            let (angle, bobbing, on_head) = match part.slot {
                Slot::Body => (0.0, true, false),
                Slot::ArmBack => (pose.arm_back, true, false),
                Slot::ArmFront => (pose.arm_front, true, false),
                Slot::LegBack => (-pose.legs, false, false),
                Slot::LegFront => (pose.legs, false, false),
                Slot::Head => (0.0, true, true),
                Slot::EyesOpen if !pose.blink => (0.0, true, true),
                Slot::EyesClosed if pose.blink => (0.0, true, true),
                Slot::Mouth(m) if m == pose.mouth => (0.0, true, true),
                Slot::Brows(b) if b == pose.brows => (0.0, true, true),
                Slot::EyesOpen | Slot::EyesClosed | Slot::Mouth(_) | Slot::Brows(_) => continue,
            };
            let mut at = if bobbing { base.pre_translate(0.0, pose.bob) } else { base };
            if on_head {
                at = at.pre_translate(self.neck.0, self.neck.1).pre_rotate(pose.head).pre_translate(-self.neck.0, -self.neck.1);
            }
            let at = at.pre_translate(part.joint.0, part.joint.1).pre_rotate(angle).pre_translate(-part.pivot.0, -part.pivot.1);
            part.sprite.draw(target, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(p: &Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
        let c = p.pixel(x, y).unwrap();
        (c.red(), c.green(), c.blue())
    }

    #[test]
    fn nhan_vat_dat_dung_cho_lat_va_doi_mieng() {
        let options = Options::default();
        let square = |color: &str| Sprite::new(&format!(r#"<rect width="10" height="10" fill="{color}"/>"#), 10.0, 10.0, &options).unwrap();
        let part = |slot, color, joint| Part { slot, sprite: square(color), pivot: (5.0, 5.0), joint };
        let puppet = Puppet { size: (100.0, 100.0), neck: (50.0, 20.0), parts: vec![part(Slot::Body, "#ff0000", (80.0, 95.0)), part(Slot::Mouth(0), "#00ff00", (50.0, 20.0)), part(Slot::Mouth(2), "#0000ff", (50.0, 20.0))] };
        let mut frame = Pixmap::new(200, 200).unwrap();
        puppet.draw(&mut frame, (100.0, 150.0), 100.0, false, &Pose::default());
        assert_eq!(pixel(&frame, 130, 145), (255, 0, 0), "thân nằm bên phải");
        assert_eq!(pixel(&frame, 100, 70), (0, 255, 0), "miệng ngậm");
        frame.fill(resvg::tiny_skia::Color::BLACK);
        puppet.draw(&mut frame, (100.0, 150.0), 100.0, true, &Pose { mouth: 2, ..Default::default() });
        assert_eq!(pixel(&frame, 70, 145), (255, 0, 0), "lật ngang thì thân sang trái");
        assert_eq!(pixel(&frame, 100, 70), (0, 0, 255), "miệng mở");
        assert!(Sprite::new("<rect", 1.0, 1.0, &options).is_err());
    }
}
