# Cài các phần mềm Video Studio cần trên máy mới (chạy bằng PowerShell, chọn "Run with PowerShell").
# Cần Windows 10/11 có winget. Mỗi mục bỏ qua nếu máy đã có.
$ErrorActionPreference = 'Continue'

function Has($cmd) { [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }
function Install($id, $name) {
  Write-Host "==> Cài $name ..." -ForegroundColor Cyan
  winget install --id $id -e --accept-source-agreements --accept-package-agreements
}

if (-not (Has winget)) { Write-Host "Máy chưa có winget (App Installer trong Microsoft Store). Cài nó trước rồi chạy lại." -ForegroundColor Red; exit 1 }

if (-not (Has git))    { Install 'Git.Git' 'Git for Windows (Claude Code cần để chạy lệnh)' } else { Write-Host "Git: đã có" }
if (-not (Has node))   { Install 'OpenJS.NodeJS.LTS' 'Node.js' } else { Write-Host "Node.js: đã có" }
if (-not (Has ffmpeg)) { Install 'Gyan.FFmpeg' 'ffmpeg' }       else { Write-Host "ffmpeg: đã có" }
if (-not (Has python) -and -not (Has py)) { Install 'Python.Python.3.12' 'Python' } else { Write-Host "Python: đã có" }

# Claude Code: cài bản chính thức rồi bắt người dùng đăng nhập bằng tài khoản của máy này.
if (-not (Has claude)) {
  Write-Host "==> Cài Claude Code ..." -ForegroundColor Cyan
  irm https://claude.ai/install.ps1 | iex
} else { Write-Host "Claude Code: đã có" }

Write-Host ""
Write-Host "Xong. Đóng cửa sổ này, mở cửa sổ PowerShell MỚI, gõ:  claude" -ForegroundColor Green
Write-Host "và đăng nhập tài khoản Claude của máy này (một lần). Sau đó mở Video Studio."

Read-Host "Nhấn Enter để đóng"
