; Bộ cài Video Studio bản Slint: cài cho riêng người dùng, không cần quyền quản trị, không đụng app cũ.
; Build:  makensis /INPUTCHARSET UTF8 installer\setup.nsi   (sau `cargo build --release`)
Unicode true
!include "MUI2.nsh"

!define APP "Video Studio (Slint)"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\VideoStudioSlint"

Name "${APP}"
OutFile "..\ban-cai-dat\VideoStudioSlint-setup.exe"
InstallDir "$LOCALAPPDATA\VideoStudioSlint"
RequestExecutionLevel user
; Có thư mục di-kem (tạo bằng installer\dong_goi.py) thì bộ cài kèm giọng đọc, nhận giọng và ffmpeg.
; Nén từng file: gói này lớn, nén liền một khối rất lâu và cài chậm.
!if /FileExists "..\di-kem\python\python.exe"
  !define DIKEM
  SetCompressor lzma
!else
  SetCompressor /SOLID lzma
!endif
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\video-studio-slint.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Vietnamese"

Section "install"
  SetOutPath "$INSTDIR"
  File "..\target\release\video-studio-slint.exe"
  File "..\assets\icon.ico"
  File "..\assets\cai-dat-may-moi.ps1"
!ifdef DIKEM
  ; bỏ bản cũ trước để không lẫn thư viện hai phiên bản
  IfFileExists "$INSTDIR\di-kem\python\python.exe" 0 +2
    RMDir /r "$INSTDIR\di-kem"
  DetailPrint "Chép giọng đọc, nhận giọng và ffmpeg (khoảng 2,3 GB)…"
  SetOutPath "$INSTDIR\di-kem"
  File /r /x __pycache__ "..\di-kem\*.*"
  SetOutPath "$INSTDIR"
!endif
  WriteUninstaller "$INSTDIR\go-cai-dat.exe"
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\video-studio-slint.exe" "" "$INSTDIR\icon.ico"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\video-studio-slint.exe" "" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\go-cai-dat.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  ; máy mới: hỏi trước khi cài thêm phần mềm; cài im lặng thì bỏ qua
  MessageBox MB_YESNO|MB_ICONQUESTION "Cài thêm các phần mềm Video Studio cần (Git, Node.js, ffmpeg, Python, Claude Code)?$\r$\nCần mạng, mất vài phút. Phần nào máy đã có sẽ được bỏ qua." /SD IDNO IDNO done
  ExecWait 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\cai-dat-may-moi.ps1"'
  done:
SectionEnd

; Gỡ đúng những file đã cài. Không xoá đệ quy: dữ liệu dự án và cấu hình của người dùng không bị đụng.
Section "Uninstall"
  Delete "$INSTDIR\video-studio-slint.exe"
  ; do tính năng cập nhật để lại
  Delete "$INSTDIR\video-studio-slint.old"
  Delete "$INSTDIR\video-studio-slint.new"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\cai-dat-may-moi.ps1"
  Delete "$INSTDIR\go-cai-dat.exe"
  ; thư mục này do bộ cài tạo (và Python sinh thêm file đệm trong đó); chỉ xoá khi đúng là gói đi kèm
  IfFileExists "$INSTDIR\di-kem\python\python.exe" 0 +2
    RMDir /r "$INSTDIR\di-kem"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\${APP}.lnk"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
