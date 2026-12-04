# Đóng gói một bản cập nhật: build, ký file exe, ghi latest.json vào ban-cap-nhat\. Không tự đăng lên đâu cả.
# Trước khi chạy: ghi địa chỉ https vào assets\update_url.txt, tăng "version" trong Cargo.toml, đóng app.
param(
    [string]$Notes = "",
    # khoá BÍ MẬT để ký. Mất file này thì các máy đã cài không nhận bản mới nữa; lộ thì người khác ký giả được.
    [string]$KeyFile = "$env:USERPROFILE\.video-studio-slint-khoa-ky.xml",
    # build chéo (Jenkins trên Linux: x86_64-pc-windows-gnu). Để trống = build trên Windows như thường.
    [string]$Target = "",
    # đăng luôn thành GitHub Release (cần gh đã đăng nhập; địa chỉ phải là .../releases/latest/download/ của repo đó)
    [switch]$Publish
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

# đường dẫn dùng "/" để chạy được cả Windows lẫn Linux
$url = "$(Get-Content "$root/assets/update_url.txt" -Raw -Encoding utf8)".Trim()
if (-not $url.StartsWith('https://')) { throw "Chưa ghi địa chỉ https:// vào assets/update_url.txt" }
if ((Get-Content "$root/Cargo.toml" -Raw) -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"') { throw "Không đọc được version trong Cargo.toml" }
$version = $Matches[1]
if ($Publish) {
    if ($url -notmatch '^https://github\.com/([^/]+/[^/]+)/releases/latest/download/?$') { throw "-Publish cần địa chỉ GitHub Releases trong assets/update_url.txt" }
    $repo = $Matches[1]
}

$rsa = [System.Security.Cryptography.RSACryptoServiceProvider]::new(3072)
$embedded = "$(Get-Content "$root/assets/update_pubkey.xml" -Raw)".Trim()
if (Test-Path $KeyFile) {
    $rsa.FromXmlString((Get-Content $KeyFile -Raw))
    if ($embedded.Contains('<Modulus>') -and $embedded -ne $rsa.ToXmlString($false)) {
        throw "Khoá ký $KeyFile không khớp assets/update_pubkey.xml: máy đã cài sẽ từ chối bản này."
    }
} else {
    # đã từng gắn khoá công khai vào app mà giờ mất khoá bí mật: dừng lại, đừng lặng lẽ tạo khoá khác
    if ($embedded.Contains('<Modulus>')) {
        throw "Không thấy khoá ký $KeyFile. Chép lại từ bản sao lưu; tạo khoá mới thì máy đã cài sẽ không cập nhật được."
    }
    [System.IO.File]::WriteAllText($KeyFile, $rsa.ToXmlString($true))
    Write-Host "Đã tạo khoá ký mới: $KeyFile  <- SAO LƯU file này, đừng gửi cho ai." -ForegroundColor Yellow
}
[System.IO.File]::WriteAllText("$root/assets/update_pubkey.xml", $rsa.ToXmlString($false))

if ($Target) { $cargo = 'build', '--release', '--locked', '--target', $Target; $bin = "$root/target/$Target/release" }
else { $cargo = 'build', '--release', '--offline'; $bin = "$root/target/release" }
Push-Location $root
# file exe được gửi đi: đừng để lộ tên user Windows qua đường dẫn mã nguồn bên trong nó
$flags = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$HOME=~"
try { cargo @cargo; if ($LASTEXITCODE -ne 0) { throw "Build lỗi (app đang mở?)" } }
finally { $env:CARGO_ENCODED_RUSTFLAGS = $flags; Pop-Location }

$out = "$root/ban-cap-nhat"
New-Item -ItemType Directory -Force $out | Out-Null
$exe = "$out/video-studio-slint-$version.exe"
Copy-Item "$bin/video-studio-slint.exe" $exe -Force
$signature = [Convert]::ToBase64String($rsa.SignData([System.IO.File]::ReadAllBytes($exe), 'SHA256'))
$json = @{ version = $version; signature = $signature; notes = $Notes } | ConvertTo-Json
[System.IO.File]::WriteAllText("$out/latest.json", $json)

if ($Publish) {
    $text = if ($Notes) { $Notes } else { "Bản $version" }
    gh release create "v$version" $exe "$out/latest.json" --repo $repo --title "v$version" --notes $text
    if ($LASTEXITCODE -ne 0) { throw "Đăng Release lỗi (bản v$version đã có? tăng version trong Cargo.toml)" }
    Write-Host "Đã đăng bản $version lên https://github.com/$repo/releases" -ForegroundColor Green
} else {
    Write-Host "Xong bản $version. Upload 2 file này lên $url (file exe trước, latest.json sau):" -ForegroundColor Green
    Write-Host "  $exe"
    Write-Host "  $out/latest.json"
}
