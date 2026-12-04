---
name: yt-seo
description: >-
  Viết phần mô tả, tag và văn bản hướng tìm kiếm cho một video YouTube, nhắm
  vào đúng cụm từ mà người thật gõ. Dùng khi người dùng nói "viết mô tả",
  "tag", "SEO", "giúp video dễ được tìm thấy", "không ai tìm ra video này".
  Luôn trả lời bằng tiếng Việt. (Write description, tags and search text.)
---

# yt-seo

Tìm kiếm là đòn bẩy nhỏ hơn đóng gói, nhưng lớn hơn người ta tưởng với video dài hạn (evergreen). Với video nhắm vào feed của người đăng ký, hãy nói thẳng điều đó và dồn công sức cho `/yt-package`.

**Ngôn ngữ:** viết bằng tiếng Việt, và lưu ý người Việt hay gõ tìm kiếm CÓ DẤU lẫn KHÔNG DẤU (ví dụ "hoc tieng anh"). Với từ khoá quan trọng, nêu cả hai dạng khi làm bài kiểm tra truy vấn.

## Trước khi viết

1. Đọc `~/.claude/youtube/voice.md` nếu có. Đó là hồ sơ giọng của người dùng: cách họ nói trước camera, những từ họ không bao giờ dùng, họ đang nói với ai, họ không chịu khẳng định điều gì. Nếu chưa có, xin **ba video của chính họ**, đọc hoặc chép lời, suy ra giọng rồi viết file đó. Kịch bản sai giọng còn tệ hơn không có kịch bản, vì họ phải đọc to nó lên.
2. Không bao giờ bịa số liệu, kết quả hay nguồn. Nếu một con số sẽ làm câu mạnh hơn mà bạn không có, hãy hỏi người dùng hoặc viết câu không có số.

## Phần mô tả

- **Hai dòng đầu là những dòng duy nhất có người đọc.** Chúng hiện trước chữ "...xem thêm" và là đoạn trích khi tìm kiếm. Nói video cho họ điều gì, bằng chính những từ họ sẽ gõ.
- Sau đó là đường dẫn hoặc tài nguyên, nếu có, để nó nằm trên phần gập.
- Rồi đến chapter (`/yt-chapters` viết giúp).
- Rồi mới đến bản dài: nội dung gồm những gì, dành cho ai, giả định người xem đã biết gì.

## Tag, nói thật

Tag là tín hiệu yếu và YouTube đã nói vậy. Dùng chúng để phân biệt - cách viết khác nhau, tên công cụ, các từ viết tắt người ta thực sự gõ - rồi dừng. Mười lăm cái là đủ. Một bức tường tag không phải chiến lược và việc nhồi tag không liên quan vi phạm điều khoản.

## Bài kiểm tra truy vấn

Trước khi giao bất cứ thứ gì, viết ra ba truy vấn tìm kiếm mà video này nên thắng, và kiểm tra tiêu đề cùng hai dòng mô tả đầu có chứa các từ trong truy vấn đó. Nếu không, vấn đề nằm ở tiêu đề, không phải mô tả.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
