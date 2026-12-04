---
name: yt-viral
description: >-
  Tìm điều đang thực sự hiệu quả trong ngách của người dùng trên YouTube và
  xếp hạng theo mức mỗi video vượt xa chính kênh của nó, rồi gọi tên công
  thức. Dùng khi người dùng nói "đang hot gì bây giờ", "tìm video viral trong
  ngách của tôi", "sao video này nổ", nghiên cứu đối thủ, hoặc cần bộ mẫu
  tham khảo (swipe file). Luôn trả lời bằng tiếng Việt. (Find what is working
  in a niche.)
---

# yt-viral

Số lượt xem thô xếp hạng quy mô kênh, không phải ý tưởng. Skill này xếp hạng theo **bội số so với median của chính từng kênh**, cách duy nhất để câu hỏi nói về video chứ không phải về kênh.

**Ngôn ngữ:** báo cáo bằng tiếng Việt; giữ nguyên tiêu đề gốc của video được phân tích và chú thích nghĩa tiếng Việt nếu là ngôn ngữ khác.

```bash
python3 swipe.py collected.json --min 2.0
```

## Thu thập đầu vào

Cần **ít nhất bốn video mỗi kênh** nếu không median vô nghĩa, và công cụ sẽ bỏ qua kênh đó và báo cho bạn biết. Thu thập theo cách người dùng muốn - `yt-dlp --flat-playlist -J` trên link kênh là nhanh nhất, trang công khai cũng được, danh sách làm tay cũng được.

```json
[{"channel":"...","title":"...","views":412000,"url":"...","duration":613}]
```

**Chỉ đọc, không cạo dữ liệu bằng tài khoản.** Chỉ dùng danh sách công khai, không bao giờ dùng phiên đã đăng nhập, không bao giờ dùng thông tin đăng nhập tài khoản của người dùng.

## Đọc kết quả

Bội số là tín hiệu. Dòng công thức là nhận định về TIÊU ĐỀ, đối chiếu với [21 công thức](../yt-script/hooks.json) - nó không khẳng định vì sao video thành công, và bạn nên nói rõ điều đó khi trình bày. Công thức được nhận diện dựa trên mẫu tiếng Anh, nên với tiêu đề tiếng Việt hãy tự kiểm tra lại.

Trả lại: năm video đầu cùng bội số, công thức mỗi cái dùng, và MỘT điểm cấu trúc chung của chúng. Rồi câu khó hơn - trong số đó người dùng thực sự làm được cái nào trong tuần này, bằng giọng của họ, với những gì họ đang có.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
