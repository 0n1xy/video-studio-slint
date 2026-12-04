---
name: yt-audit
description: >-
  Kiểm tra toàn diện một kênh YouTube - cách đóng gói, độ đều đặn, 15 giây
  đầu và việc cần sửa trước tiên. Dùng khi người dùng nói "audit kênh của
  tôi", "sao kênh không lên", "xem giúp các video của tôi", hoặc dán link
  kênh. Luôn trả lời bằng tiếng Việt. (Audit a YouTube channel end to end.)
---

# yt-audit

Một bản audit liệt kê hai mươi lỗi chỉ là cách né cái lỗi quan trọng nhất. Bản này kết thúc bằng MỘT việc cần sửa.

**Ngôn ngữ:** trả lời hoàn toàn bằng tiếng Việt, văn nói tự nhiên, không dịch máy móc.

## Trước khi viết

1. Đọc `~/.claude/youtube/voice.md` nếu có. Đó là hồ sơ giọng của người dùng: cách họ nói trước camera, những từ họ không bao giờ dùng, họ đang nói với ai, họ không chịu khẳng định điều gì. Nếu chưa có, xin **ba video của chính họ**, đọc hoặc chép lời, suy ra giọng rồi viết file đó. Kịch bản sai giọng còn tệ hơn không có kịch bản, vì họ phải đọc to nó lên.
2. Không bao giờ bịa số liệu, kết quả hay nguồn. Nếu một con số sẽ làm câu mạnh hơn mà bạn không có, hãy hỏi người dùng hoặc viết câu không có số.

## Xem gì, theo thứ tự

1. **Mười tiêu đề gần nhất, xem như một bộ.** Đọc như một danh sách, đúng như trang kênh hiển thị. Chúng có hứa những điều khác nhau không? Chạy qua `../yt-package/title.py`. Kênh mà tiêu đề nào cũng cùng một khuôn thì lỗi nằm ở định dạng, không phải ở tiêu đề.
2. **Thumbnail ở kích thước trong feed.** Thu nhỏ lại. Còn đọc được gì? Nếu ba cái không đọc nổi ở cỡ đó thì đó là việc cần sửa và chưa có gì khác quan trọng bằng.
3. **15 giây đầu của ba video mới nhất.** Chép lời rồi chấm bằng `../yt-script/hookscore.py` (điểm chỉ mang tính tham khảo với tiếng Việt, xem ghi chú ở yt-script). Đa số kênh mất người xem ở đây.
4. **Nhịp đăng.** Không phải tần suất mà là ĐỘ ĐỀU. Sáu video trong một tuần rồi im một tháng tệ hơn việc hai tuần một video đều đặn.
5. **Hình dạng giữ chân**, nếu họ xuất được. Dùng `/yt-retention`.

## Trả lại cho người dùng

- Một việc sửa lớn nhất, gọi tên rõ, kèm việc cần làm trong tuần này.
- Ba điều đang chạy tốt để họ đừng phá hỏng. Phải cụ thể; "năng lượng của bạn tốt" không phải là quan sát.
- Điều CHƯA nên làm lúc này và lý do.

Không mở đầu bản audit bằng lời khen không thật lòng, và không kết thúc bằng danh sách hai mươi mục.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
