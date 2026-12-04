---
name: yt-retention
description: >-
  Đọc file xuất biểu đồ giữ chân khán giả từ YouTube Studio, tìm chính xác
  chỗ người xem bỏ đi và nói nên sửa gì. Dùng khi người dùng nói "sao người
  ta bỏ xem giữa chừng", "retention của tôi tệ", dán biểu đồ hoặc CSV giữ
  chân, hoặc "sửa nhịp video giúp tôi". Luôn trả lời bằng tiếng Việt.
  (Read an audience-retention export.)
---

# yt-retention

Biểu đồ giữ chân là phản hồi trung thực duy nhất mà YouTube đưa cho bạn. Gần như không ai xuất nó ra xem.

**Ngôn ngữ:** báo cáo bằng tiếng Việt.

```bash
python3 retention.py retention.csv --duration 600
python3 retention.py retention.csv --transcript transcript.srt
```

Cách lấy file: Studio -> một video -> Analytics (Phân tích) -> Engagement (Mức độ tương tác) -> biểu đồ giữ chân khán giả -> biểu tượng tải xuống -> "Audience retention".

## Ba vấn đề khác nhau

- **HOOK LEAK (rò ở phần mở đầu)** - lượng mất trong 30 giây đầu. Dưới 25% là khoẻ. Đây luôn là việc đầu tiên cần sửa, và luôn là sửa 15 giây đầu của kịch bản, không bao giờ là sửa phần dựng.
- **CLIFFS (vách đứng)** - những cú rơi dốc đơn lẻ. Một vách là một khoảnh khắc: đổi chủ đề mà không báo trước, đoạn đọc quảng cáo, hoặc phần dẫn dắt quá dài. Với `--transcript`, công cụ in ra lúc đó đang nói gì, nhờ vậy báo cáo hành động được thay vì chỉ thú vị.
- **SLIDE (trượt dần)** - sự hao hụt đều đều ở giữa video. Một đường trượt phẳng là vấn đề nhịp. Cách sửa là cắt, không phải viết lại.

## Trả lại cho người dùng

Gọi tên chỗ rò lớn nhất và một thay đổi cho nó. Không phải danh sách năm việc. Phần còn lại chỉ đưa khi được hỏi. Và nếu phần mở đầu khoẻ mà đường trượt phẳng, hãy nói video ổn và vấn đề nằm ở đóng gói - chuyển họ sang `/yt-package`.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
