# Build bản cập nhật bằng Jenkins trên VPS

Pipeline (`../Jenkinsfile`) tạo file `.exe` cho Windows và `latest.json`, ký, rồi đặt vào `/srv/vs/video-studio` trên VPS.
Nó **không** tạo bộ cài `setup.exe`: bộ cài cần thư mục `di-kem` (~1 GB, không nằm trong git), vẫn đóng gói trên máy Windows.

## Làm một lần trên máy Windows
1. Ghi địa chỉ tải vào `assets/update_url.txt`, ví dụ `https://update.ten-mien.com/video-studio/`.
2. Chạy `powershell -ExecutionPolicy Bypass -File installer/phat-hanh.ps1`. Lần đầu nó tạo khoá ký
   `%USERPROFILE%\.video-studio-slint-khoa-ky.xml`. **Sao lưu file này, không đưa lên git.**
3. Commit `assets/update_url.txt` và `assets/update_pubkey.xml`, rồi push.
4. Đóng gói lại bộ cài một lần để máy người dùng có nút "Cập nhật".

## Trên VPS
1. Jenkins cần chạy được lệnh `docker` và có plugin **Docker Pipeline**.
   Nếu Jenkins chạy trong container, thư mục workspace phải trùng đường dẫn giữa máy chủ và container.
2. Tạo thư mục xuất, cho user chạy Jenkins quyền ghi:
   `sudo mkdir -p /srv/vs/video-studio && sudo chown jenkins /srv/vs/video-studio`
3. Phát thư mục qua HTTPS (cổng 80, 443 phải còn trống; đã có nginx thì trỏ nginx vào thư mục này):
   `docker run -d --name vs-update --restart unless-stopped -p 80:80 -p 443:443 -v /srv/vs:/srv:ro -v caddy_data:/data caddy:2 caddy file-server --domain update.ten-mien.com --root /srv`
4. Jenkins > Credentials > thêm loại **Secret file**, ID `vs-khoa-ky`, tải file khoá ký lên.
   Ai quản trị Jenkins đều lấy được khoá này, nên đặt mật khẩu mạnh và đừng mở Jenkins không HTTPS.
5. Tạo job **Pipeline script from SCM**, trỏ tới repo (riêng tư nên cần deploy key chỉ đọc), nhánh `main`.

## Mỗi bản mới
Tăng `version` trong `Cargo.toml`, chạy `cargo build` để cập nhật `Cargo.lock`, commit, push, rồi bấm **Build with Parameters**.
Quên tăng `version` thì máy người dùng không thấy bản mới.
