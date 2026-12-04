"""Nhận giọng nói thành dòng phụ đề bằng faster-whisper (chạy trên máy, không gửi video đi đâu).

  python stt.py --setup                          # cài môi trường + tải mô hình (khoảng 720 MB, chỉ khi người dùng đồng ý)
  venv/python stt.py --input v.mp4 --out s.json  # [{"a": giây, "b": giây, "text": "..."}]
  python stt.py --selftest
Mã thoát 4 = chưa cài.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
VENV = os.path.join(HERE, "venv")
VPY = os.path.join(VENV, "Scripts", "python.exe") if os.name == "nt" else os.path.join(VENV, "bin", "python")
MODEL = os.path.join(HERE, "models", "small")
PACKAGE = "faster-whisper==1.2.1"

# Khung dọc: mỗi dòng ngắn để đọc kịp
MAX_CHARS = 32
MAX_SECONDS = 3.5
MAX_GAP = 0.6


def group_words(words):
    """words: [(bắt đầu, kết thúc, chữ)] -> dòng phụ đề. Ngắt khi quá dài, quá lâu, im lâu, hoặc hết câu."""
    lines, cur = [], None
    for start, end, raw in words:
        word = raw.strip()
        if not word:
            continue
        if cur and (len(cur["text"]) + 1 + len(word) > MAX_CHARS or end - cur["a"] > MAX_SECONDS or start - cur["b"] > MAX_GAP):
            lines.append(cur)
            cur = None
        if cur:
            cur["text"] += " " + word
            cur["b"] = end
        else:
            cur = {"a": start, "b": end, "text": word}
        if word[-1] in ".?!…":
            lines.append(cur)
            cur = None
    if cur:
        lines.append(cur)
    return [{"a": round(x["a"], 2), "b": round(max(x["b"], x["a"] + 0.3), 2), "text": x["text"]} for x in lines]


def bundled():
    """Bộ nhận giọng đi kèm app (VS_PACK do app đặt): trả (python, thư mục mô hình) hoặc None."""
    pack = os.environ.get("VS_PACK")
    if not pack:
        return None
    py, model = os.path.join(pack, "python", "python.exe"), os.path.join(pack, "whisper-small")
    return (py, model) if os.path.isfile(py) and os.path.isfile(os.path.join(model, "model.bin")) else None


if bundled():
    VPY, MODEL = bundled()


def installed():
    return os.path.isfile(VPY) and os.path.isfile(os.path.join(MODEL, "model.bin"))


def run(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise SystemExit("Cài đặt thất bại: " + "\n".join((r.stderr or r.stdout).strip().splitlines()[-4:]))


def setup():
    if not os.path.isfile(VPY):
        uv = shutil.which("uv")
        run([uv, "venv", "--python", "3.12", VENV] if uv else [sys.executable, "-m", "venv", VENV])
        run([uv, "pip", "install", "--python", VPY, PACKAGE] if uv else [VPY, "-m", "pip", "install", PACKAGE])
    if not os.path.isfile(os.path.join(MODEL, "model.bin")):
        run([VPY, "-c", "import sys; from faster_whisper import download_model; download_model('small', output_dir=sys.argv[1])", MODEL])


def load_audio(path, ffmpeg):
    """Giải mã bằng ffmpeg (16 kHz, mono): bộ đọc PyAV đi kèm faster-whisper không hợp với bản PyAV mới."""
    import numpy as np

    r = subprocess.run([ffmpeg, "-v", "error", "-i", path, "-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"], capture_output=True)
    if r.returncode != 0 or not r.stdout:
        raise SystemExit("Không đọc được tiếng của video (video không có âm thanh?)")
    return np.frombuffer(r.stdout, dtype=np.float32)


def transcribe(path, language, ffmpeg):
    from faster_whisper import WhisperModel

    model = WhisperModel(MODEL, device="cpu", compute_type="int8")
    segments, _ = model.transcribe(load_audio(path, ffmpeg), language=language or None, word_timestamps=True, vad_filter=True, beam_size=5, condition_on_previous_text=False)
    lines = []
    for seg in segments:  # gom theo từng đoạn của mô hình để không dính hai câu làm một
        lines += group_words([(w.start, w.end, w.word) for w in (seg.words or [])])
    return lines


def selftest():
    w = [(0.0, 0.3, " Xin"), (0.3, 0.6, " chào."), (0.7, 1.0, " Hôm"), (1.0, 1.3, " nay"), (3.0, 3.2, " mình")]
    got = group_words(w)
    assert [x["text"] for x in got] == ["Xin chào.", "Hôm nay", "mình"], got
    long = group_words([(i * 0.2, i * 0.2 + 0.2, "chữ") for i in range(30)])
    assert all(len(x["text"]) <= MAX_CHARS and x["b"] - x["a"] <= MAX_SECONDS + 0.01 for x in long), long
    assert " ".join(x["text"] for x in long) == " ".join(["chữ"] * 30), "không được mất chữ"
    assert group_words([(1.0, 1.0, "a")])[0]["b"] == 1.3
    assert group_words([]) == []
    print("stt selftest OK")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--setup", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--input")
    ap.add_argument("--out")
    ap.add_argument("--language", default="vi")
    ap.add_argument("--ffmpeg", default="ffmpeg")
    a = ap.parse_args()
    if a.selftest:
        return selftest()
    if a.setup:
        return setup()
    if not installed():
        print("CHUA_CAI", file=sys.stderr)
        raise SystemExit(4)
    # gọi bằng Python khác (ví dụ Claude gõ "python stt.py") thì chạy lại bằng Python của bộ đi kèm
    if bundled() and os.path.normcase(os.path.abspath(sys.executable)) != os.path.normcase(os.path.abspath(VPY)):
        env = {k: v for k, v in os.environ.items() if k not in ("PYTHONHOME", "PYTHONPATH")}
        env.update(PYTHONNOUSERSITE="1", PYTHONIOENCODING="utf-8")
        raise SystemExit(subprocess.run([VPY, os.path.abspath(__file__)] + sys.argv[1:], env=env).returncode)
    if not (a.input and a.out):
        raise SystemExit("Cần --input và --out")
    os.environ["HF_HUB_OFFLINE"] = "1"  # chỉ dùng mô hình đã có, không gọi mạng
    lines = transcribe(a.input, a.language, a.ffmpeg)
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(lines, f, ensure_ascii=False)


if __name__ == "__main__":
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8")
    main()
