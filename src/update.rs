// Cập nhật app từ hosting riêng: chỉ thay file chương trình, không cài lại. Trên host có hai file:
// `latest.json` và `video-studio-slint-<phiên bản>.exe` (tạo bằng installer/phat-hanh.ps1).
// Chỉ nhận file có chữ ký khớp khoá công khai gắn sẵn trong app, nên host bị chiếm cũng không đẩy được mã lạ.
use crate::claude::hidden;
use crate::{App, Background, Pending, State};
use std::path::Path;
use std::process::Stdio;

const URL: &str = include_str!("../assets/update_url.txt");
const PUBKEY: &str = include_str!("../assets/update_pubkey.xml");
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(serde::Deserialize, Debug, Clone)]
pub struct Manifest {
    pub version: String,
    /// chữ ký RSA-SHA256 của file exe, dạng base64
    pub signature: String,
    #[serde(default)]
    pub notes: String,
}

pub enum Done {
    Checked(Result<Option<Manifest>, String>),
    Installed(Result<String, String>),
}

fn base() -> Option<&'static str> {
    let url = URL.trim().trim_end_matches('/');
    (url.starts_with("https://") && PUBKEY.contains("<Modulus>")).then_some(url)
}

/// Có địa chỉ và khoá thì mới hiện nút cập nhật.
pub fn configured() -> bool {
    base().is_some()
}

fn number(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// latest.json -> bản mới hơn bản đang chạy (nếu có).
fn newer(json: &str, current: &str) -> Result<Option<Manifest>, String> {
    let m: Manifest = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|x| format!("File latest.json trên host bị lỗi: {x}"))?;
    let theirs = number(&m.version).ok_or("Số phiên bản trên host không đúng dạng 1.2.3.")?;
    Ok((Some(theirs) > number(current)).then_some(m))
}

fn curl(url: &str, extra: &[&std::ffi::OsStr]) -> Result<Vec<u8>, String> {
    let out = hidden("curl").args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20", "--max-time", "900"]).args(extra).arg(url).stdin(Stdio::null()).output().map_err(|x| format!("Không chạy được curl: {x}"))?;
    if !out.status.success() {
        return Err(format!("Không tải được từ host: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout)
}

fn check() -> Result<Option<Manifest>, String> {
    let url = base().ok_or("App này chưa được cấu hình địa chỉ cập nhật.")?;
    newer(&String::from_utf8_lossy(&curl(&format!("{url}/latest.json"), &[])?), VERSION)
}

/// Kiểm chữ ký bằng .NET có sẵn trong Windows (không cần thêm thư viện).
fn signed(file: &Path, signature: &str, pubkey: &str) -> bool {
    const SCRIPT: &str = "$ErrorActionPreference='Stop'; $r=[System.Security.Cryptography.RSACryptoServiceProvider]::new(); $r.FromXmlString($env:VS_KEY); if(-not $r.VerifyData([System.IO.File]::ReadAllBytes($env:VS_FILE),'SHA256',[Convert]::FromBase64String($env:VS_SIG))){exit 1}";
    hidden("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]).env("VS_FILE", file).env("VS_SIG", signature).env("VS_KEY", pubkey.trim()).env_remove("PSModulePath").stdin(Stdio::null()).output().is_ok_and(|o| o.status.success())
}

/// Windows cho đổi tên file đang chạy: cất bản cũ thành .old rồi đặt bản mới vào đúng chỗ.
fn swap(exe: &Path, new: &Path) -> Result<(), String> {
    let old = exe.with_extension("old");
    if old.exists() {
        std::fs::remove_file(&old).map_err(|_| "Đã cập nhật một lần rồi. Đóng app, mở lại rồi mới cập nhật tiếp.")?;
    }
    std::fs::rename(exe, &old).map_err(|x| format!("Không thay được file app: {x}"))?;
    std::fs::rename(new, exe).map_err(|x| {
        let _ = std::fs::rename(&old, exe);
        format!("Không thay được file app: {x}")
    })
}

fn install(m: &Manifest) -> Result<String, String> {
    let url = base().ok_or("App này chưa được cấu hình địa chỉ cập nhật.")?;
    number(&m.version).ok_or("Số phiên bản không hợp lệ.")?; // sẽ ghép vào địa chỉ tải
    let exe = std::env::current_exe().map_err(|x| x.to_string())?;
    let new = exe.with_extension("new");
    let result = curl(&format!("{url}/video-studio-slint-{}.exe", m.version), &["-o".as_ref(), new.as_os_str()]).and_then(|_| {
        if !signed(&new, &m.signature, PUBKEY) {
            return Err("File tải về sai chữ ký nên đã bỏ, app giữ nguyên bản cũ.".into());
        }
        swap(&exe, &new)
    });
    let _ = std::fs::remove_file(&new);
    result.map(|()| m.version.clone())
}

/// Dọn bản cũ còn lại từ lần cập nhật trước.
pub fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("old"));
    }
}

impl State {
    fn spawn_update(&self, work: impl FnOnce() -> Done + Send + 'static) {
        let tx = self.background.0.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Background::Update(work()));
        });
    }

    pub fn check_update(&mut self, app: &App) {
        if self.start_job(app, "Đang kiểm tra bản cập nhật…", false) {
            self.toast(app, "Đang kiểm tra bản cập nhật…", false);
            self.spawn_update(|| Done::Checked(check()));
        }
    }

    pub fn install_update(&mut self, app: &App, m: Manifest) {
        if self.start_job(app, "Đang tải bản cập nhật…", false) {
            self.toast(app, "Đang tải bản cập nhật, đừng đóng app…", false);
            self.spawn_update(move || Done::Installed(install(&m)));
        }
    }

    pub fn update_done(&mut self, app: &App, done: Done) {
        self.end_job(app);
        match done {
            Done::Checked(Err(x)) | Done::Installed(Err(x)) => self.toast(app, x, true),
            Done::Checked(Ok(None)) => self.toast(app, format!("Bạn đang dùng bản mới nhất ({VERSION})."), false),
            Done::Checked(Ok(Some(m))) => {
                if app.get_dialog().is_empty() {
                    let title = format!("Có bản mới {} (đang dùng {VERSION})", m.version);
                    let notes = m.notes.clone();
                    self.ask(app, Pending::Update(m), "confirm", title, &notes, "", "Tải và cập nhật");
                }
            }
            Done::Installed(Ok(version)) => self.toast(app, format!("Đã cập nhật lên {version}. Đóng app rồi mở lại để dùng bản mới."), false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_phien_ban() {
        let json = |v: &str| format!("\u{feff}{{\"version\":\"{v}\",\"signature\":\"x\"}}");
        assert_eq!(newer(&json("0.10.0"), "0.9.5").unwrap().unwrap().version, "0.10.0");
        assert!(newer(&json("0.1.0"), "0.1.0").unwrap().is_none() && newer(&json("0.0.9"), "0.1.0").unwrap().is_none());
        assert!(newer(&json("../x"), "0.1.0").is_err() && newer("<html>", "0.1.0").is_err());
    }

    /// Ký bằng đúng cách của phat-hanh.ps1, rồi app phải nhận file đúng, từ chối file bị sửa, và thay được file.
    #[test]
    fn chu_ky_va_thay_file() {
        let dir = std::env::temp_dir().join(format!("vs-slint-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, new) = (dir.join("a.exe"), dir.join("a.new"));
        std::fs::write(&exe, b"cu").unwrap();
        std::fs::write(&new, b"moi").unwrap();
        let sign = "$r=[System.Security.Cryptography.RSACryptoServiceProvider]::new(2048); $r.ToXmlString($false); [Convert]::ToBase64String($r.SignData([System.IO.File]::ReadAllBytes($env:VS_FILE),'SHA256'))";
        let out = hidden("powershell.exe").args(["-NoProfile", "-Command", sign]).env("VS_FILE", &new).env_remove("PSModulePath").output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let mut lines = text.lines();
        let (key, signature) = (lines.next().unwrap(), lines.next().unwrap());
        assert!(signed(&new, signature, key));
        assert!(!signed(&exe, signature, key) && !signed(&new, "AAAA", key));
        swap(&exe, &new).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"moi");
        assert_eq!(std::fs::read(dir.join("a.old")).unwrap(), b"cu");
        assert!(swap(&exe, &dir.join("khong-co")).is_err() && exe.is_file(), "hỏng giữa chừng thì còn nguyên app");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
