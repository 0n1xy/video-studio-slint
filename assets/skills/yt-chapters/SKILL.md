---
name: yt-chapters
description: >-
  Viết chapter (mốc thời gian) cho video YouTube từ bản chép lời, kiểm tra
  theo đúng luật của YouTube để chapter thực sự hiển thị. Dùng khi người dùng
  nói "thêm chapter", "timestamp", "chia video thành các phần". Luôn trả lời
  bằng tiếng Việt. (Write YouTube chapters from a transcript.)
---

# yt-chapters

**Ngôn ngữ:** tên chapter và mọi giải thích đều bằng tiếng Việt.

```bash
python3 chapters.py transcript.srt --target 8
```

## Các luật bắt buộc

Danh sách chapter vi phạm bất kỳ luật nào dưới đây sẽ không thành chapter, khối chữ chỉ nằm im trong phần mô tả:

- Mục đầu tiên phải là **00:00**.
- Phải có **ít nhất ba** mục.
- Mỗi mục dài **ít nhất 10 giây**.

Công cụ kiểm tra cả ba điều và báo khi danh sách không hợp lệ, thay vì để bạn dán lên.

## Đặt lại tên mọi dòng

`chapters.py` tìm RANH GIỚI khá tốt: nó chấm các quãng ngừng thật của bạn theo mức độ từ vựng thay đổi qua đó. Tên chapter nó đưa ra chỉ là các từ khoá chủ đề, tức là bản nháp. Một chapter tên "Thumbnail Tiêu đề Đóng gói" chỉ là chỗ giữ chỗ. Hãy viết lại mỗi tên thành lời hứa của phần đó, theo giọng người dùng, từ ba đến năm từ.

Chapter cũng là công cụ chẩn đoán giữ chân: nếu một phần không đặt được tên trong năm từ thì nó là hai phần, hoặc nó là phần độn.

Lưu ý: công cụ tìm ranh giới dựa trên từ vựng nên với tiếng Việt vẫn dùng được, nhưng hãy kiểm tra lại ranh giới bằng cách đọc lướt bản chép lời.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
