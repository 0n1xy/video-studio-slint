# Đóng gói một bản cập nhật: build, ký file exe, ghi latest.json vào ban-cap-nhat\. Không tự đăng lên đâu cả.
# Trước khi chạy: ghi địa chỉ https vào assets\update_url.txt, tăng "version" trong Cargo.toml, đóng app.
param(
    [string]$Notes = "",
    # khoá BÍ MẬT để ký. Mất file này thì các máy đã cài không nhận bản mới nữa; lộ thì người khác ký giả được.
    [string]$KeyFile = "$env:USERPROFILE\.video-studio-slint-khoa-ky.xml"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

$url = "$(Get-Content "$root\assets\update_url.txt" -Raw -Encoding utf8)".Trim()
if (-not $url.StartsWith('https://')) { throw "Chưa ghi địa chỉ https:// vào assets\update_url.txt" }
if ((Get-Content "$root\Cargo.toml" -Raw) -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"') { throw "Không đọc được version trong Cargo.toml" }
$version = $Matches[1]

$rsa = [System.Security.Cryptography.RSACryptoServiceProvider]::new(3072)
if (Test-Path $KeyFile) {
    $rsa.FromXmlString((Get-Content $KeyFile -Raw))
} else {
    # đã từng gắn khoá công khai vào app mà giờ mất khoá bí mật: dừng lại, đừng lặng lẽ tạo khoá khác
    if ("$(Get-Content "$root\assets\update_pubkey.xml" -Raw)".Contains('<Modulus>')) {
        throw "Không thấy khoá ký $KeyFile. Chép lại từ bản sao lưu; tạo khoá mới thì máy đã cài sẽ không cập nhật được."
    }
    [System.IO.File]::WriteAllText($KeyFile, $rsa.ToXmlString($true))
    Write-Host "Đã tạo khoá ký mới: $KeyFile  <- SAO LƯU file này, đừng gửi cho ai." -ForegroundColor Yellow
}
[System.IO.File]::WriteAllText("$root\assets\update_pubkey.xml", $rsa.ToXmlString($false))

Push-Location $root
try { cargo build --release --offline; if ($LASTEXITCODE -ne 0) { throw "Build lỗi (app đang mở?)" } }
finally { Pop-Location }

$out = "$root\ban-cap-nhat"
New-Item -ItemType Directory -Force $out | Out-Null
$exe = "$out\video-studio-slint-$version.exe"
Copy-Item "$root\target\release\video-studio-slint.exe" $exe -Force
$signature = [Convert]::ToBase64String($rsa.SignData([System.IO.File]::ReadAllBytes($exe), 'SHA256'))
$json = @{ version = $version; signature = $signature; notes = $Notes } | ConvertTo-Json
[System.IO.File]::WriteAllText("$out\latest.json", $json)

Write-Host "Xong bản $version. Upload 2 file này lên $url (file exe trước, latest.json sau):" -ForegroundColor Green
Write-Host "  $exe"
Write-Host "  $out\latest.json"
