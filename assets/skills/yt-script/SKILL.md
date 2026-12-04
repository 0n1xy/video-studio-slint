---
name: yt-script
description: >-
  Viết kịch bản video YouTube từ một ý tưởng thô - các phương án hook theo 21
  công thức, có chấm điểm, rồi đến kịch bản lời nói đầy đủ có đánh dấu các
  nhịp giữ chân. Dùng mỗi khi người dùng cần kịch bản video, một hook, câu mở
  đầu, "nói gì bây giờ", "viết video tiếp theo của tôi", hoặc sắp quay mà chưa
  có 15 giây đầu. Luôn viết kịch bản bằng tiếng Việt. (Write a YouTube script
  from a raw idea.)
---

# yt-script

Từ một ý tưởng thành một kịch bản mà người xem xem đến hết.

**Ngôn ngữ:** toàn bộ hook và kịch bản viết bằng tiếng Việt, văn NÓI (câu ngắn, từ đời thường, đọc to lên không vấp), không dịch từ công thức tiếng Anh. Giữ nguyên tên công thức bằng tiếng Anh để đối chiếu với `hooks.json`, nhưng ví dụ và câu hook phải là tiếng Việt.

Hai công cụ nằm trong thư mục này và cả hai đều chạy được. Hãy dùng chúng. Không ước lượng hook bằng mắt.

```bash
python3 hookscore.py hooks.txt              # xếp hạng các phương án hook
python3 hookscore.py --hook "một dòng"      # chấm một hook
```

**Ghi chú về tiếng Việt:** các mẫu nhận diện trong `hookscore.py` và `hooks.json` được xây dựng và hiệu chỉnh trên hook tiếng Anh. Với hook tiếng Việt, các thang điểm như độ ngắn (BREVITY), độ cụ thể (SPECIFICITY: có số, có tên) vẫn có ích, nhưng phần nhận diện "công thức" và điểm tò mò có thể sai. Hãy coi điểm là tham khảo, nói rõ điều này với người dùng, và quyết định cuối dựa vào việc đọc to hook lên nghe có muốn xem tiếp không.

## Trước khi viết

1. Đọc `~/.claude/youtube/voice.md` nếu có. Đó là hồ sơ giọng của người dùng: cách họ nói trước camera, những từ họ không bao giờ dùng, họ đang nói với ai, họ không chịu khẳng định điều gì. Nếu chưa có, xin **ba video của chính họ**, đọc hoặc chép lời, suy ra giọng rồi viết file đó. Kịch bản sai giọng còn tệ hơn không có kịch bản, vì họ phải đọc to nó lên.
2. Không bao giờ bịa số liệu, kết quả hay nguồn. Nếu một con số sẽ làm câu mạnh hơn mà bạn không có, hãy hỏi người dùng hoặc viết câu không có số. (Với video có kiến thức thật, kết hợp với quy tắc kịch bản có nguồn: tra ít nhất ba nguồn và ghi vào `sources.md`.)

## Cấu trúc

**15 giây đầu là toàn bộ công việc.** Nó phải làm ba việc, không thì video rò: xác nhận cú click mà tiêu đề đã hứa, mở ra một câu hỏi mà người xem không thể đóng lại, và chứng minh phần thưởng có thật.

1. **Hook.** Viết NĂM cái theo [21 công thức](hooks.json), chạy qua `hookscore.py`, giữ hai cái cao nhất và cho người dùng xem cả hai kèm điểm. Không bao giờ chỉ đưa một hook.
2. **Khúc rẽ** (0:15-0:45). Nói video sẽ làm gì trong một câu, rồi bắt đầu làm luôn. Không giới thiệu kênh, không "trước khi bắt đầu", không xin đăng ký. Đó là nguyên nhân phổ biến nhất của vách đứng ở giây 30.
3. **Thân bài.** Mỗi nhịp một ý. Đánh dấu mỗi nhịp bằng thứ ĐANG HIỆN TRÊN MÀN HÌNH, không chỉ lời nói - một người nói trước camera mà không có gì để nhìn thì là podcast.
4. **Phần thưởng.** Trao đúng thứ hook đã hứa, nói rõ là bạn đang trao: "đây là prompt, mình để trong phần mô tả".
5. **Kết.** Một lời kêu gọi. Không phải ba.

## Trả lại cho người dùng

- hai hook tốt nhất kèm bảng điểm
- kịch bản theo từng nhịp, với `[TRÊN MÀN HÌNH: ...]` ở mỗi nhịp
- thời lượng ước tính (tiếng Việt đọc khoảng 150-170 chữ mỗi phút; nói rõ con số bạn dùng)
- một dòng nêu công thức mà hook thắng dùng và vì sao hợp với ý tưởng này

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
