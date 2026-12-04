# Bộ nhân vật và bối cảnh vẽ bằng code (Remotion)

Nhân vật và bối cảnh là SVG/React: **không tốn credit tạo ảnh, và khuôn mặt nhân vật không bao giờ đổi giữa các cảnh**, vì khuôn mặt chỉ được định nghĩa một lần trong `Character.tsx`.

## Cài vào dự án Remotion

```bash
cp -r .studio/kit work/<ten>/src/kit      # tạo work/<ten>/src/kit/ ; không sửa file trong kit, hãy dùng props
```
`tsconfig.json` của dự án cần `"resolveJsonModule": true` (để import file `.mouth.json`).

## Nhân vật

```tsx
import {Character, Background, standTop, useMouth} from './kit';
<Character pose="wave" expression="happy" hairStyle="bun" outfit="#2E9E6B" width={600} />
```

| Prop | Giá trị |
|---|---|
| `pose` | `idle` `wave` `point` `think` `cheer` `talk` |
| `expression` | `neutral` `happy` `surprised` `sad` `thinking` |
| `mouth` | 0..1 độ mở miệng (từ `useMouth`); bỏ trống thì dùng miệng của biểu cảm |
| `hairStyle` | `short` `bun` `long` |
| `skin` `hair` `outfit` `accent` `pants` | màu CSS |
| `flip` | lật ngang (nhìn sang trái) |
| `width` | px; chiều cao = width × 1.9; chân sát đáy khung |
| `alive` | tự chớp mắt và nhún thở (mặc định bật) |

**Quy tắc nhất quán:** mỗi nhân vật trong một video có một bộ props cố định (`skin`, `hair`, `hairStyle`, `outfit`, `accent`, `pants`). Khai báo một hằng `const LAN = {...}` rồi dùng `<Character {...LAN} pose=... />` ở mọi cảnh. Chỉ đổi `pose`, `expression`, `mouth`, `flip`, `width`. Nhiều nhân vật thì mỗi người một hằng với màu khác nhau. Không thay nhân vật bằng ảnh AI hay ảnh ghép giữa chừng.

## Bối cảnh

```tsx
const {width, height} = useVideoConfig();
<Background kind="classroom" width={width} height={height} />   // 'plain' | 'classroom' | 'park'; plain nhận tint="#DFF5EA"
<div style={{position: 'absolute', left: x, top: standTop(height, 600)}}> <Character width={600} /> </div>   // chân chạm sàn
```
Dùng được cho khung dọc 1080×1920 và ngang 1920×1080 (nhân vật `width` ≈ 600 cho dọc, ≈ 420 cho ngang). `floorY(height)` là đường sàn nếu cần đặt vật khác.

## Khớp miệng với lời đọc

`tts.py` sinh file `<tên>.mouth.json` cạnh `<tên>.wav` (độ mở miệng theo từng 1/30 giây). Mỗi câu thoại:

```tsx
import line01 from './voice/01.mouth.json';           // chép file .mouth.json vào src/
const Speaker = ({track}: {track: MouthTrack}) => { const mouth = useMouth(track); return <Character pose="talk" expression="happy" mouth={mouth} {...LAN} />; };

<Sequence from={startFrame} durationInFrames={Math.ceil(seconds * 30)}>
  <Audio src={staticFile('voice/01.wav')} />          // wav chép vào public/voice/
  <Speaker track={line01} />
</Sequence>
```
`useMouth` phải nằm trong `<Sequence>` bắt đầu cùng lúc với `<Audio>` của câu đó. Câu không có thoại thì không truyền `mouth` (nhân vật dùng miệng của biểu cảm). Nhiều nhân vật nói xen kẽ: chỉ nhân vật đang nói nhận `mouth`, người còn lại `expression="neutral"`.

## Giới hạn

Nhân vật dạng cắt giấy hoạt hình đơn giản (khuôn mặt tròn, tay chân đoạn thẳng), không có xoay đầu ba chiều, không đi bộ, không cầm đồ vật. Cần thứ đó thì thêm bằng SVG chồng lên (bảng, sách…), hoặc nhờ người dùng mở rộng bộ kit, đừng tự thay bằng ảnh AI.
