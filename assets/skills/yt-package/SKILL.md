---
name: yt-package
description: >-
  Viết và kiểm tra tiêu đề cùng thumbnail của một video YouTube như một cặp,
  soát việc bị cắt chữ, trùng ý và mơ hồ trước khi đăng. Dùng khi người dùng
  nói "gợi ý tiêu đề", "đặt tên video này là gì", "chữ trên thumbnail", "CTR
  thấp", đóng gói, hoặc muốn đổi tên video đã đăng. Luôn trả lời bằng tiếng
  Việt. (Write and lint title + thumbnail as one pairing.)
---

# yt-package

Tiêu đề và thumbnail là MỘT đơn vị. Viết rời nhau là lý do phần lớn đóng gói thất bại: thumbnail lặp lại tiêu đề, và nửa diện tích để thu hút click nói cùng một điều hai lần.

**Ngôn ngữ:** tiêu đề và chữ trên thumbnail viết bằng tiếng Việt (có dấu), tự nhiên như người Việt nói chuyện, không dịch từ tiêu đề tiếng Anh.

```bash
python3 title.py --title "..." --thumb "AI LÀM HẾT"
python3 title.py titles.txt            # mỗi dòng một tiêu đề, xếp hạng
```

## Trước khi viết

1. Đọc `~/.claude/youtube/voice.md` nếu có. Đó là hồ sơ giọng của người dùng: cách họ nói trước camera, những từ họ không bao giờ dùng, họ đang nói với ai, họ không chịu khẳng định điều gì. Nếu chưa có, xin **ba video của chính họ**, đọc hoặc chép lời, suy ra giọng rồi viết file đó. Kịch bản sai giọng còn tệ hơn không có kịch bản, vì họ phải đọc to nó lên.
2. Không bao giờ bịa số liệu, kết quả hay nguồn. Nếu một con số sẽ làm câu mạnh hơn mà bạn không có, hãy hỏi người dùng hoặc viết câu không có số.

## Các luật công cụ kiểm tra, và lý do

- **60 ký tự** là chỗ tìm kiếm trên máy tính bắt đầu cắt, **40** là chỗ feed trang chủ trên điện thoại cắt. Cả hai đều được báo vì chúng hỏng theo cách khác nhau: cắt trên máy tính mất phần đuôi, cắt trên điện thoại có thể mất cả chủ thể.
- **Thumbnail không được lặp lại tiêu đề.** Từ khác, lời hứa giống.
- **Tối đa ba từ trên thumbnail.** Ở cỡ feed, từ thứ tư chỉ là một vệt xám.
- **Một con số, một cái tên hoặc một ngày** thắng mọi tính từ bạn có.
- **Hai từ viết hoa toàn bộ** là giới hạn trước khi tiêu đề đọc như spam.

## Viết mười, giữ hai

Tạo mười tiêu đề, chạy hết qua `title.py`, cho người dùng xem ba cái cao nhất kèm điểm và vấn đề cụ thể của từng cái. Với cái thắng, viết brief thumbnail: nét mặt, bố cục khung hình, ba từ, và nền phải làm gì để giữ độ tương phản ở cỡ feed.

Lưu ý: giới hạn 60/40 tính theo ký tự, tiếng Việt có dấu vẫn tính mỗi chữ cái một ký tự, nhưng tiếng Việt thường dài hơn tiếng Anh nên hay vượt ngưỡng. Hãy ưu tiên tiêu đề ngắn.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
