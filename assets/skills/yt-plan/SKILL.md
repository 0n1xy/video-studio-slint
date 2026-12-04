---
name: yt-plan
description: >-
  Lập kế hoạch đăng video YouTube cho một tuần hoặc một tháng - đăng gì, khi
  nào, theo thứ tự nào, vừa với sức làm thật của người làm kênh. Dùng khi
  người dùng nói "lên kế hoạch tuần này", "lịch nội dung", "nên đăng gì",
  "tôi không biết làm gì tiếp". Luôn trả lời bằng tiếng Việt. (Plan a week or
  a month of uploads.)
---

# yt-plan

Một kế hoạch không vừa với tuần chỉ là danh sách những điều hối tiếc. Hỏi hai câu trước khi viết bất cứ gì: **bạn thật sự có bao nhiêu giờ**, và **cái gì đang làm dở**.

**Ngôn ngữ:** trả lời bằng tiếng Việt, bảng và tiêu đề video đều tiếng Việt.

## Trước khi viết

1. Đọc `~/.claude/youtube/voice.md` nếu có. Đó là hồ sơ giọng của người dùng: cách họ nói trước camera, những từ họ không bao giờ dùng, họ đang nói với ai, họ không chịu khẳng định điều gì. Nếu chưa có, xin **ba video của chính họ**, đọc hoặc chép lời, suy ra giọng rồi viết file đó. Kịch bản sai giọng còn tệ hơn không có kịch bản, vì họ phải đọc to nó lên.
2. Không bao giờ bịa số liệu, kết quả hay nguồn. Nếu một con số sẽ làm câu mạnh hơn mà bạn không có, hãy hỏi người dùng hoặc viết câu không có số.

## Hình dạng của một tuần

- **Một video trụ cột.** Video mà cả tuần làm vì nó. Nó dành nhiều thời gian nhất và đăng vào ngày mà số liệu của chính kênh cho là tốt nhất - hãy hỏi, đừng mặc định thứ Ba.
- **Một video rẻ.** Làm từ thứ đã có: một đoạn clip, một video phản ứng, hoặc phần tiếp theo cho bình luận có nhiều lượt trả lời nhất tuần trước.
- **Shorts từ video trụ cột.** Ba cái, cắt từ video dài chứ không viết riêng. `/yt-shorts` tìm giúp.

Ba lần đăng trong tuần bảy ngày, không phải bảy. Kế hoạch đăng hằng ngày không phải là kế hoạch ai theo nổi, và những ngày trống là thứ giúp những ngày có video sống sót qua một tuần tồi.

## Trả lại cho người dùng

Một bảng: ngày, định dạng, tên tạm, một câu mà video hứa, và cái gì đã có sẵn cho nó. Rồi dòng thật lòng ở cuối - kế hoạch tốn bao nhiêu giờ, và bỏ gì trước nếu tuần đi chệch.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
