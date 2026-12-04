"""Tạo thư mục di-kem (tài nguyên đi theo app) từ những gì đã cài trên máy này. Không tải gì từ mạng.

  python installer/dong_goi.py "D:\\Work\\VideoStudio\\.studio"

Cần: giọng đọc (.studio/tts/venv) và nhận giọng (.studio/stt) đã cài, ffmpeg trong PATH.
Kết quả:  di-kem/python         (Python rời, chép sang máy/thư mục khác vẫn chạy, kèm sẵn thư viện)
          di-kem/hf, voices     (mô hình giọng đọc, file thật thay cho liên kết trong cache Hugging Face; giọng mẫu)
          di-kem/whisper-small  (mô hình nhận giọng)
          di-kem/ffmpeg         (ffmpeg, ffprobe)
"""
import os
import shutil
import sys
from pathlib import Path

MODELS = ["models--pnnbao-ump--VieNeu-TTS-v3-Turbo", "models--OpenMOSS-Team--MOSS-Audio-Tokenizer-Nano-ONNX"]
SKIP = shutil.ignore_patterns("__pycache__", "*.pyc", "_virtualenv.pth", "_virtualenv.py")
# nhận giọng dùng chung Python với giọng đọc: chỉ chép thêm những gói bên giọng đọc chưa có
STT_ONLY = ["faster_whisper", "ctranslate2", "av"]


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    studio = Path(sys.argv[1])
    venv = studio / "tts" / "venv"
    stt_libs = studio / "stt" / "venv" / "Lib" / "site-packages"
    whisper = studio / "stt" / "models" / "small"
    if not (stt_libs / "faster_whisper").is_dir() or not (whisper / "model.bin").is_file():
        raise SystemExit("Chưa cài bộ nhận giọng trong dự án này.")
    tools = {}
    for name in ("ffmpeg", "ffprobe"):
        found = shutil.which(name)
        if not found:
            raise SystemExit(f"Không thấy {name} trong PATH.")
        tools[name] = Path(found).resolve()  # đi theo lối tắt của WinGet tới file thật
    cfg = dict(l.split("=", 1) for l in (venv / "pyvenv.cfg").read_text(encoding="utf-8").splitlines() if "=" in l)
    base = Path({k.strip(): v.strip() for k, v in cfg.items()}["home"]).resolve()
    hub = Path(os.environ.get("HF_HUB_CACHE") or Path.home() / ".cache" / "huggingface" / "hub")
    out = Path(__file__).resolve().parent.parent / "di-kem"
    if out.exists():
        raise SystemExit(f"{out} đã có. Đổi tên hoặc xoá nó rồi chạy lại.")
    tmp = out.with_name("di-kem.dang-tao")  # chỉ đổi tên thành di-kem khi đã chép đủ
    if tmp.exists():
        raise SystemExit(f"{tmp} còn sót từ lần chạy dở. Xoá nó rồi chạy lại.")

    print(f"Python gốc: {base}")
    shutil.copytree(base, tmp / "python", ignore=SKIP)
    print("Thư viện của bộ giọng…")
    shutil.copytree(venv / "Lib" / "site-packages", tmp / "python" / "Lib" / "site-packages", ignore=SKIP, dirs_exist_ok=True)

    print("Thư viện nhận giọng…")
    target = tmp / "python" / "Lib" / "site-packages"
    for lib in STT_ONLY:
        found = [p for p in stt_libs.iterdir() if p.name in (lib, lib + ".libs") or (p.name.startswith(lib + "-") and p.name.endswith(".dist-info"))]
        assert any(p.name == lib for p in found), f"thiếu {lib}"
        for p in found:
            if (target / p.name).exists():
                raise SystemExit(f"{p.name} đã có trong bộ giọng đọc: kiểm tra phiên bản trước khi gộp.")
            shutil.copytree(p, target / p.name, ignore=SKIP)
    shutil.copytree(whisper, tmp / "whisper-small", ignore=shutil.ignore_patterns(".cache"))

    print(f"ffmpeg: {tools['ffmpeg'].parent}")
    (tmp / "ffmpeg").mkdir()
    for name, source in tools.items():
        shutil.copy2(source, tmp / "ffmpeg" / f"{name}.exe")
    for doc in ("LICENSE", "README.txt"):  # giấy phép GPL đi kèm file chạy
        if (tools["ffmpeg"].parent.parent / doc).is_file():
            shutil.copy2(tools["ffmpeg"].parent.parent / doc, tmp / "ffmpeg" / doc)

    for name in MODELS:
        src = hub / name
        rev = (src / "refs" / "main").read_text().strip()
        print(f"Mô hình {name} @ {rev[:8]}…")
        dst = tmp / "hf" / "hub" / name
        (dst / "refs").mkdir(parents=True)
        (dst / "refs" / "main").write_text(rev)
        # copytree đi theo liên kết, nên đích nhận file thật
        shutil.copytree(src / "snapshots" / rev, dst / "snapshots" / rev)
        if (src / ".no_exist").is_dir():  # các file Hugging Face đã biết là không tồn tại
            shutil.copytree(src / ".no_exist", dst / ".no_exist")

    # giọng tuỳ chọn (file mẫu + cấu hình) nằm cạnh venv; chỉ lấy thư mục đang dùng, không lấy voices-off
    if (venv.parent / "voices").is_dir():
        shutil.copytree(venv.parent / "voices", tmp / "voices")

    tmp.rename(out)
    files = [p for p in out.rglob("*") if p.is_file()]
    assert (out / "python" / "python.exe").is_file()
    assert not any(p.is_symlink() for p in out.rglob("*")), "còn liên kết trong bộ đóng gói"
    print(f"Xong: {out}  ({len(files)} file, {sum(p.stat().st_size for p in files) / 2**20:.0f} MB)")


if __name__ == "__main__":
    for s in (sys.stdout, sys.stderr):
        s.reconfigure(encoding="utf-8")
    main()
