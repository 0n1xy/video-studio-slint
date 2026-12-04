---
name: yt-edit
description: >-
  Biến bản chép lời của một đoạn quay thô thành danh sách cắt (edit decision
  list): khoảng lặng, từ đệm, đoạn nói lại, kèm timecode. Dùng khi người dùng
  nói "dựng giúp", "cắt khoảng lặng", "làm gọn video", "tôi nói dài dòng quá",
  hoặc muốn rút ngắn footage từ bản chép lời. Luôn trả lời bằng tiếng Việt.
  (Turn a transcript into an edit decision list.)
---

# yt-edit

Danh sách cắt từ bản chép lời có timecode. Công cụ in ra các điểm cắt. Bạn tự áp dụng chúng.

**Ngôn ngữ:** báo cáo bằng tiếng Việt.

```bash
python3 deadair.py transcript.srt              # srt, vtt hoặc whisper json
python3 deadair.py transcript.srt --floor 0.35 --json
```

Chưa có bản chép lời? Hãy xin hoặc tạo trước - `whisper`, `faster-whisper`, hoặc phụ đề tự động YouTube tạo khi đăng bản không công khai đều dùng được. Không đoán thời gian.

## Nó tìm gì

- **DEAD** - khoảng lặng dài hơn ngưỡng, được cắt từ GIỮA để hai bên vẫn giữ một nhịp thở. Cắt sát vào lời nói làm đoạn đã gọn nghe như đang thở hổn hển.
- **FILLER** - những cue chỉ có từ đệm kiểu "um", "so yeah", "basically".
- **REPEAT** - một câu bị nói lại từ đầu. So với cue lời nói thật gần nhất chứ không phải cue ngay trước đó, vì đa số các lần quay lại đều có một tiếng "ờ" xen giữa hai lần thử.

Lưu ý tiếng Việt: danh sách từ đệm của công cụ viết cho tiếng Anh, nên các từ như "ờ", "ừm", "thì là", "kiểu như" có thể không bị nhận ra là FILLER. Hãy tự đọc lại bản chép lời để bổ sung các điểm cắt đó. Phần DEAD (khoảng lặng) và REPEAT dựa vào thời gian và độ giống nhau của câu nên vẫn dùng được.

## Nó không làm gì

Nó không động vào file media. Nó không có ý kiến gì về B-roll. Con số cắt 40% trong báo cáo là 40% của LỜI NÓI; nếu video có một đoạn demo im lặng dài thì con số đó sai - hãy đối chiếu báo cáo với footage trước khi tin vào thời lượng ở cuối.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
