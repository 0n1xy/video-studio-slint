---
name: yt-shorts
description: >-
  Tìm các video Shorts ẩn trong một video dài và viết chúng, dùng bản chép
  lời để chọn những khoảnh khắc đứng được một mình. Dùng khi người dùng nói
  "cắt thành shorts", "clip đoạn này", "tái sử dụng video này", "nên cắt
  đoạn nào". Luôn trả lời bằng tiếng Việt. (Find the Shorts inside a long
  video.)
---

# yt-shorts

Một Short cắt từ video dài không phải là clip của khoảnh khắc hay nhất. Nó là khoảnh khắc **sống được khi không có video xung quanh**, một tập nhỏ hơn nhiều.

**Ngôn ngữ:** dòng mở đầu mới, chữ trên màn hình và ghi chú đều bằng tiếng Việt.

## Chọn đoạn

Đọc bản chép lời và tìm các đoạn dài 20-55 giây thoả cả ba điều:

1. Mở bằng một ý trọn vẹn. Nếu câu đầu cần phút trước đó để hiểu thì nó không phải Short.
2. Có một khúc rẽ - một khẳng định, rồi điều gì đó làm nó phức tạp hơn hoặc chứng minh nó.
3. Kết bằng một câu chốt, không phải nói trôi đi.

Xếp hạng các ứng viên và cho người dùng xem năm cái đầu cùng timecode và câu đầu tiên, để họ loại một cái mà không cần đọc cả bản chép lời.

## Viết từng cái

- **Một câu mở đầu MỚI.** Câu của video dài giả định bối cảnh mà người xem này không có. Viết câu thay thế và chạy qua `../yt-script/hookscore.py` (điểm chỉ tham khảo với tiếng Việt, xem ghi chú ở yt-script).
- **Chữ trên màn hình cho hai giây đầu**, dùng từ khác với câu nói.
- **Điểm lặp vòng**: câu cuối dọn đường để câu đầu trả lời nó.
- Ghi chú khung dọc - phần nào bị cắt khỏi khung 16:9 và điều đó có quan trọng không.

## Cổng cuối

Skill này không đăng gì cả. Skill viết, người dùng đăng. Mỗi kết quả kết thúc bằng một khối để người dùng copy, và dòng cuối cùng của mỗi lần chạy luôn là câu hỏi: **đăng luôn, hay sửa tiếp?**
