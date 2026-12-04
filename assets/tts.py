"""Tạo giọng đọc tiếng Việt bằng VieNeu-TTS v3 Turbo (https://github.com/pnnbao97/VieNeu-TTS), chạy trên CPU.

Lần chạy đầu tự tạo môi trường riêng (venv cạnh file này, dùng `uv` nếu có) và cài gói `vieneu`;
mô hình tải về lần gọi đầu tiên (vài trăm MB). Không đụng tới Python hệ thống.

  python .studio/tts/tts.py --list-voices
  python .studio/tts/tts.py --text "Xin chào các bạn" --voice "Mai Anh" --out work/x/voice.wav
  python .studio/tts/tts.py --lines-file work/x/cau.txt --out-dir work/x/voice   # mỗi dòng một file 01.wav, 02.wav…

Kết quả JSON in ra stdout: [{"file": "...", "seconds": 3.42, "text": "..."}]. Log đi vào stderr.
Có thể chèn [cười] [thở dài] [hắng giọng] vào văn bản (thử nghiệm).
"""
import argparse
import contextlib
import json
import os
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
VENV = os.path.join(HERE, "venv")
VPY = os.path.join(VENV, "Scripts", "python.exe") if os.name == "nt" else os.path.join(VENV, "bin", "python")
DEFAULT_VOICE = "Ngọc Linh"
SAMPLE_RATE = 48000  # v3 Turbo


def log(*a):
    print(*a, file=sys.stderr, flush=True)


def load_lexicon():
    """Bảng phát âm: .studio/tts/pronounce.json, dạng {"Antoree": "An tô ri"}. Thay nguyên từ, không phân biệt hoa thường."""
    p = os.path.join(HERE, "pronounce.json")
    try:
        with open(p, encoding="utf-8") as f:
            d = json.load(f)
        return {k: v for k, v in d.items() if isinstance(k, str) and isinstance(v, str) and k.strip() and not k.startswith("_")}
    except (OSError, ValueError):
        return {}


def apply_lexicon(text, lex):
    import re

    for word in sorted(lex, key=len, reverse=True):
        text = re.sub(r"(?<![\w])" + re.escape(word) + r"(?![\w])", lex[word], text, flags=re.IGNORECASE)
    return text


EN_VOICE = "en-US-AvaNeural"
EN_TRIES = 5
EN_TAG = r"<en>(.*?)</en>"
GAP_SEC = 0.12  # nghỉ ngắn giữa đoạn Việt và đoạn Anh


def english_audio(text):
    """Đọc một cụm tiếng Anh bằng edge-tts (giọng bản xứ), trả về mảng float32 mono ở SAMPLE_RATE. Cần mạng."""
    import asyncio
    import tempfile

    import numpy as np

    try:
        import edge_tts
    except ImportError:
        log("Cài edge-tts (lần đầu, vài giây)...")
        uv = shutil.which("uv")
        run([uv, "pip", "install", "--python", sys.executable, "edge-tts"] if uv else [sys.executable, "-m", "pip", "install", "edge-tts"])
        import edge_tts
    ff = find_ffmpeg()
    if not ff:
        raise RuntimeError("Cần ffmpeg để ghép tiếng Anh.")
    fd, mp3 = tempfile.mkstemp(suffix=".mp3")
    os.close(fd)
    try:
        for attempt in range(1, EN_TRIES + 1):  # đường tới dịch vụ hay chập chờn: một lần lỗi chưa phải mất mạng
            try:
                # mặc định chỉ chờ kết nối 10 giây, đường mạng chậm là hết giờ
                asyncio.run(asyncio.wait_for(edge_tts.Communicate(text, EN_VOICE, connect_timeout=30).save(mp3), 60))
                break
            except Exception as ex:  # noqa: BLE001
                if attempt == EN_TRIES:
                    raise
                log(f"Giọng Anh chưa phản hồi ({type(ex).__name__}), thử lại lần {attempt + 1}/{EN_TRIES}…")
                time.sleep(2 * attempt)
        r = subprocess.run([ff, "-v", "error", "-i", mp3, "-f", "f32le", "-ar", str(SAMPLE_RATE), "-ac", "1", "-"], capture_output=True)
        if r.returncode or not r.stdout:
            raise RuntimeError("ffmpeg không giải mã được giọng tiếng Anh")
        return np.frombuffer(r.stdout, dtype=np.float32).copy()
    finally:
        os.remove(mp3)


def infer_mixed(tts, text, lex, kw):
    """Đoạn trong <en>…</en> đọc bằng giọng Anh, phần còn lại bằng giọng VieNeu; ghép liền thành một file.
    Lỗi mạng/ffmpeg ở đoạn Anh -> đọc đoạn đó bằng giọng Việt (có accent) và báo trong log."""
    import re

    import numpy as np

    parts = re.split(EN_TAG, text, flags=re.S | re.I)
    if len(parts) == 1:
        return tts.infer(apply_lexicon(text, lex), **kw)
    vi_rms, pieces = [], []  # pieces: (is_en, audio)
    for i, part in enumerate(parts):
        part = part.strip()
        if not part or not re.search(r"\w", part):
            continue
        if i % 2 == 1:
            try:
                pieces.append((True, english_audio(part)))
                continue
            except Exception as ex:  # noqa: BLE001
                log(f"! Không đọc được tiếng Anh '{part}' ({type(ex).__name__}: {ex}); dùng giọng Việt thay thế")
        a = np.asarray(tts.infer(apply_lexicon(part, lex), **kw), dtype=np.float32).reshape(-1)
        vi_rms.append(float(np.sqrt((a**2).mean())))
        pieces.append((False, a))
    ref = sum(vi_rms) / len(vi_rms) if vi_rms else None
    out, gap = [], np.zeros(int(SAMPLE_RATE * GAP_SEC), dtype=np.float32)
    for is_en, a in pieces:
        if is_en and ref:  # đưa độ to đoạn Anh về ngang đoạn Việt
            rms = float(np.sqrt((a**2).mean())) + 1e-9
            a = np.clip(a * min(ref / rms, 4.0), -1.0, 1.0)
        if out:
            out.append(gap)
        out.append(a)
    return np.concatenate(out) if out else np.zeros(1, dtype=np.float32)


def run(cmd):
    r = subprocess.run(cmd, stdout=sys.stderr, stderr=sys.stderr)
    if r.returncode:
        raise SystemExit(f"Lệnh lỗi ({r.returncode}): {' '.join(cmd)}")


def find_ffmpeg():
    p = shutil.which("ffmpeg")
    if p:
        return p
    import glob

    c = glob.glob(os.path.expandvars(r"%LOCALAPPDATA%\Microsoft\WinGet\Packages\Gyan.FFmpeg*\ffmpeg-*\bin\ffmpeg.exe"))
    return c[0] if c else None


def postfx(path, speed, formant, pitch):
    """Hậu xử lý bằng ffmpeg: speed = tốc độ (giữ cao độ); formant = nâng cao độ VÀ âm sắc cùng lúc (quá lớn sẽ chipmunk);
    pitch = nâng cao độ nhưng giữ âm sắc (rubberband). Cả ba chỉ nhận 0.5–2.0."""
    ff = find_ffmpeg()
    if not ff:
        raise SystemExit("Cần ffmpeg để chỉnh tốc độ/cao độ.")
    chain = []
    if formant != 1.0:
        chain += [f"asetrate={int(SAMPLE_RATE * formant)}", f"aresample={SAMPLE_RATE}", f"atempo={1 / formant:.5f}"]
    if pitch != 1.0:
        chain.append(f"rubberband=pitch={pitch}:formant=preserved")
    if speed != 1.0:
        chain.append(f"atempo={speed}")
    tmp = path + ".tmp.wav"
    run([ff, "-y", "-v", "error", "-i", path, "-af", ",".join(chain), tmp])
    os.replace(tmp, path)


def mouth_track(audio, speed=1.0, fps=30):
    """Độ mở miệng 0..1 theo từng 1/fps giây, tính từ độ to của giọng đọc (để nhân vật khớp miệng)."""
    import numpy as np

    a = np.asarray(audio, dtype=np.float32).reshape(-1)
    hop = SAMPLE_RATE // fps
    n = len(a) // hop
    if n == 0:
        return []
    rms = np.sqrt((a[: n * hop].reshape(n, hop) ** 2).mean(axis=1))
    ref = float(np.percentile(rms, 95)) + 1e-9
    env = np.clip(rms / ref, 0, 1) ** 0.8
    env = np.convolve(env, [0.25, 0.5, 0.25], mode="same")  # làm mượt để miệng không giật
    env[env < 0.12] = 0
    if speed != 1.0:  # đã đổi tốc độ bằng ffmpeg nên co giãn đường cong theo
        env = np.interp(np.linspace(0, n - 1, max(1, int(n / speed))), np.arange(n), env)
    return [round(float(v), 3) for v in env]


def bootstrap():
    if os.path.exists(VPY):
        return
    log("Lần đầu: cài VieNeu-TTS vào môi trường riêng (vài phút, vài trăm MB)...")
    try:
        uv = shutil.which("uv")
        if uv:
            run([uv, "venv", "--python", "3.12", VENV])
            run([uv, "pip", "install", "--python", VPY, "vieneu"])
        else:
            # Python quá mới (3.13+) có thể thiếu wheel cho onnxruntime; nên cài uv nếu lỗi
            run([sys.executable, "-m", "venv", VENV])
            run([VPY, "-m", "pip", "install", "vieneu"])
    except BaseException:
        shutil.rmtree(VENV, ignore_errors=True)  # để lần sau thử lại từ đầu
        raise


def bundled():
    """Bộ giọng đi kèm app (VS_PACK do app đặt): trả (python, biến môi trường) hoặc None."""
    pack = os.environ.get("VS_PACK")
    py = os.path.join(pack, "python", "python.exe") if pack else ""
    if not os.path.isfile(py):
        return None
    hf = os.path.join(pack, "hf")
    # offline: chỉ dùng mô hình trong gói, không tải gì; bỏ biến của Python máy để không lẫn thư viện
    env = {k: v for k, v in os.environ.items() if k not in ("PYTHONHOME", "PYTHONPATH")}
    env.update(HF_HOME=hf, HF_HUB_CACHE=os.path.join(hf, "hub"), HF_HUB_OFFLINE="1", PYTHONNOUSERSITE="1")
    return py, env


def voice_file(name):
    """Đường dẫn file của giọng tuỳ chọn: ưu tiên của dự án, không có thì lấy bản trong bộ giọng đi kèm."""
    own = os.path.join(HERE, "voices", name)
    pack = os.environ.get("VS_PACK")
    if os.path.exists(os.path.join(HERE, "voices", os.path.splitext(name)[0] + ".wav")) or not pack:
        return own
    return os.path.join(pack, "voices", name)


def synth(args):
    from vieneu import Vieneu

    with contextlib.redirect_stdout(sys.stderr):
        tts = Vieneu()
        if args.list_voices:
            for label, vid in tts.list_preset_voices():
                print(f"{label}", file=sys.stderr)
            vdirs = [os.path.join(HERE, "voices")] + ([os.path.join(os.environ["VS_PACK"], "voices")] if os.environ.get("VS_PACK") else [])
            custom = sorted({f[:-4] for d in vdirs if os.path.isdir(d) for f in os.listdir(d) if f.endswith(".wav")})
            print(json.dumps({"preset": [l for l, _ in tts.list_preset_voices()], "custom": custom}, ensure_ascii=False), file=sys.__stdout__)
            return
        if args.lines_file:
            with open(args.lines_file, encoding="utf-8") as f:
                lines = [l.strip() for l in f if l.strip()]
            os.makedirs(args.out_dir, exist_ok=True)
            targets = [(os.path.join(args.out_dir, f"{i + 1:02d}.wav"), t) for i, t in enumerate(lines)]
        else:
            text = args.text
            if args.text_file:
                with open(args.text_file, encoding="utf-8") as f:
                    text = f.read().strip()
            if not text or not args.out:
                raise SystemExit("Cần --text (hoặc --text-file) và --out, hoặc --lines-file và --out-dir.")
            os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
            targets = [(args.out, text)]
        # Giọng tuỳ chọn: file mẫu 3-8s ở .studio/tts/voices/<tên>.wav được nhân bản (vieneu tự khử nhiễu)
        # Cấu hình riêng của giọng tuỳ chọn: voices/<tên>.json, ví dụ {"speed": 0.9, "use_ref_codes": false}
        ref = voice_file(args.voice + ".wav")
        cfg = {}
        if os.path.exists(voice_file(args.voice + ".json")):
            with open(voice_file(args.voice + ".json"), encoding="utf-8") as f:
                cfg = json.load(f)
        speed = args.speed if args.speed is not None else float(cfg.get("speed", 1.0))
        formant = args.formant if args.formant is not None else float(cfg.get("formant", 1.0))
        pitch = args.pitch if args.pitch is not None else float(cfg.get("pitch", 1.0))
        if not all(0.5 <= v <= 2.0 for v in (speed, formant, pitch)):
            raise SystemExit("--speed, --formant, --pitch phải trong khoảng 0.5–2.0")
        if os.path.exists(ref):
            kw = {"ref_audio": ref, "use_ref_codes": False if args.no_ref_codes else bool(cfg.get("use_ref_codes", True))}
        else:
            kw = {"voice": args.voice}
        result = []
        lex = {} if args.no_lexicon else load_lexicon()
        for path, text in targets:
            audio = infer_mixed(tts, text, lex, kw)
            tts.save(audio, path)
            if (speed, formant, pitch) != (1.0, 1.0, 1.0):
                postfx(path, speed, formant, pitch)
            mouth_path = os.path.splitext(path)[0] + ".mouth.json"
            with open(mouth_path, "w", encoding="utf-8") as f:
                json.dump({"fps": 30, "values": mouth_track(audio, speed)}, f)
            result.append({"file": path, "mouth": mouth_path, "seconds": round(len(audio) / SAMPLE_RATE / speed, 3), "text": text})
            log(f"✓ {path} ({result[-1]['seconds']}s)")
    print(json.dumps(result, ensure_ascii=False), file=sys.__stdout__)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--text")
    ap.add_argument("--text-file")
    ap.add_argument("--lines-file")
    ap.add_argument("--out")
    ap.add_argument("--out-dir")
    ap.add_argument("--voice", default=DEFAULT_VOICE)
    ap.add_argument("--list-voices", action="store_true")
    ap.add_argument("--speed", type=float, help="Tốc độ đọc 0.5–2.0 (1.0 = như mô hình sinh; 0.9 = chậm hơn 10%%)")
    ap.add_argument("--formant", type=float, help="Nâng cao độ kèm âm sắc (1.1 = +1.6 bán cung); dùng nhẹ, lớn quá sẽ chipmunk")
    ap.add_argument("--pitch", type=float, help="Nâng cao độ, giữ âm sắc (1.2 = +3.2 bán cung)")
    ap.add_argument("--no-lexicon", action="store_true", help="Không áp dụng bảng phát âm pronounce.json (dùng để so sánh)")
    ap.add_argument("--no-ref-codes", action="store_true", help="Chỉ lấy âm sắc từ file mẫu, không bắt chước nhịp/phong cách của nó")
    args = ap.parse_args()
    if args.lines_file and not args.out_dir:
        raise SystemExit("--lines-file cần thêm --out-dir")
    for s in (sys.stdout, sys.stderr):
        s.reconfigure(encoding="utf-8")
    if os.environ.get("VS_TTS_CHILD") != "1":
        pack = bundled()
        if pack:
            python, env = pack
        else:
            bootstrap()
            python, env = VPY, dict(os.environ)
        env.update(VS_TTS_CHILD="1", PYTHONIOENCODING="utf-8")
        raise SystemExit(subprocess.run([python, os.path.abspath(__file__)] + sys.argv[1:], env=env).returncode)
    synth(args)


if __name__ == "__main__":
    main()
