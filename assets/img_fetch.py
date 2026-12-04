"""Lấy ảnh miễn phí vào library/ của dự án, từ Wikimedia Commons (mặc định, không cần key) hoặc Pixabay (cần key).

  python .studio/img/fetch.py --query "tyrannosaurus restoration" [--count 3]
  python .studio/img/fetch.py --source pixabay --query "mango" [--transparent] [--count 1]
  python .studio/img/fetch.py --query "pangaea map" --count 5 --list      # chỉ xem kết quả, không tải
  python .studio/img/fetch.py --selftest

Chỉ tải ẢNH (PNG/JPG), chỉ từ máy chủ của hai kho trên, tối đa 2 MB mỗi ảnh, 20 ảnh mỗi lần gọi;
mỗi thư mục đích giữ tối đa 200 ảnh. Từ Commons chỉ nhận Public domain, CC0, CC BY (không nhận SA/NC/ND).
Ảnh CC BY BẮT BUỘC ghi công: dùng trường "credit" trong kết quả. Nguồn và giấy phép ghi vào sources.md cạnh ảnh.
API key Pixabay do người dùng dán trong app (lưu ngoài thư mục dự án); script không in, không ghi key ra đâu cả.
"""
import argparse
import html
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

# .studio/img/fetch.py -> thư mục dự án
PROJECT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
FOLDERS = {"commons": "anh-commons", "pixabay": "anh-pixabay"}
MAX_BYTES = 2 * 1024 * 1024
MAX_COUNT = 20
MAX_IN_FOLDER = 200
HOSTS = {"pixabay.com", "cdn.pixabay.com", "commons.wikimedia.org", "upload.wikimedia.org", "thumb.wikimedia.org"}
UA = {"User-Agent": "VideoStudio/0.1 (desktop video tool)"}
# mã giấy phép máy đọc của Commons: pd..., cc0, cc-by-4.0, cc-by-2.5-es... ("cc-by-sa-*" không khớp vì sau "by-" phải là số)
OK_LICENSE = re.compile(r"^(pd(-[a-z0-9-]+)?|cc0|cc-zero|cc-by-\d(\.\d)?(-[a-z]{2})?)$")


def key_file():
    return os.path.join(os.environ.get("APPDATA", ""), "com.antoree.videostudio", "pixabay.key")


def allowed(url):
    u = urllib.parse.urlparse(url)
    return u.scheme == "https" and u.hostname in HOSTS


def slug(s):
    return re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-")[:40] or "anh"


def plain(s):
    """Trường tác giả của Commons là HTML -> chữ thường, gọn."""
    return " ".join(html.unescape(re.sub(r"<[^>]+>", " ", s or "")).split())[:120]


def image_info(data):
    """(đuôi file, có nền trong suốt) theo nội dung thật; None nếu không phải ảnh PNG/JPG."""
    if data[:8] == b"\x89PNG\r\n\x1a\n" and len(data) > 26:
        # byte 25 = color type: 4/6 có kênh alpha; ảnh bảng màu (3) trong suốt khi có chunk tRNS
        return ".png", data[25] in (4, 6) or (data[25] == 3 and b"tRNS" in data)
    if data[:3] == b"\xff\xd8\xff":
        return ".jpg", False
    return None


def get(url, limit):
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=30) as r:
        if not allowed(r.geturl()):
            raise ValueError("bị chuyển hướng ra ngoài kho ảnh")
        data = r.read(limit + 1)
    if len(data) > limit:
        raise ValueError("file lớn hơn giới hạn")
    return data


def get_json(url, site):
    try:
        return json.loads(get(url, 5 * 1024 * 1024))
    except urllib.error.HTTPError as ex:  # không in ex.url: URL Pixabay chứa API key
        if ex.headers.get("cf-mitigated"):
            raise SystemExit(f"{site} chặn công cụ bằng bước kiểm tra chống bot của Cloudflare (HTTP {ex.code}). Không phải lỗi key. Đừng thử lại hay tìm cách vượt; dùng --source commons.")
        raise SystemExit(f"{site} trả lỗi HTTP {ex.code} (400: yêu cầu/key sai; 429: quá số lượt gọi, đợi vài phút).")
    except urllib.error.URLError as ex:
        raise SystemExit(f"Không kết nối được {site}: {ex.reason}")


def commons_hits(pages):
    """Lọc kết quả API Commons theo giấy phép; giữ thứ tự xếp hạng tìm kiếm."""
    out = []
    for page in sorted(pages, key=lambda p: p.get("index", 0)):
        info = (page.get("imageinfo") or [{}])[0]
        meta = info.get("extmetadata") or {}

        def val(k):
            return str((meta.get(k) or {}).get("value", ""))

        code = val("License").lower()
        if not OK_LICENSE.match(code) or val("Restrictions").strip():
            continue
        if info.get("mime") not in ("image/jpeg", "image/png"):
            continue
        author = plain(val("Artist")) or "không rõ"
        name = val("LicenseShortName") or code
        needs = code.startswith("cc-by")
        if needs and author == "không rõ":
            continue  # CC BY mà không biết ghi công ai thì không dùng được
        # chỉ tải ảnh thu nhỏ cỡ chuẩn (1280, quá 2 MB thì 960); Wikimedia yêu cầu không kéo bản gốc
        thumb = info.get("thumburl") or ""
        urls = list(dict.fromkeys([thumb, thumb.replace("/1280px-", "/960px-")]))
        out.append({"id": int(page["pageid"]), "urls": urls, "author": author,
                    "page": info.get("descriptionurl", ""), "license": name, "attribution_required": needs,
                    "credit": f"{author} / Wikimedia Commons ({name})", "tags": page.get("title", "").removeprefix("File:")})
    return out


def search_commons(query, transparent, count):
    params = {"action": "query", "format": "json", "formatversion": "2", "generator": "search", "gsrnamespace": "6",
              "gsrsearch": f"{query[:100]} filetype:bitmap", "gsrlimit": str(min(max(count * 5, 20), 50)),
              "prop": "imageinfo", "iiprop": "url|mime|extmetadata", "iiurlwidth": "1280"}
    data = get_json("https://commons.wikimedia.org/w/api.php?" + urllib.parse.urlencode(params), "Wikimedia Commons")
    return commons_hits(data.get("query", {}).get("pages", []))


def search_pixabay(query, transparent, count):
    try:
        with open(key_file(), encoding="utf-8") as f:
            key = f.read().strip()
    except OSError:
        key = ""
    if not key:
        raise SystemExit('Chưa có API key Pixabay. Dùng --source commons, hoặc báo người dùng bấm nút "Kho ảnh" trên app để dán key.')
    params = {"key": key, "q": query[:100], "image_type": "all" if transparent else "photo", "safesearch": "true", "per_page": max(count * 3, 10)}
    if transparent:
        params["colors"] = "transparent"
    hits = get_json("https://pixabay.com/api/?" + urllib.parse.urlencode(params), "Pixabay")["hits"]
    return [{"id": int(h["id"]), "urls": [h.get("largeImageURL"), h.get("webformatURL")], "author": h.get("user", "?"),
             "page": h.get("pageURL", ""), "license": "Pixabay Content License", "attribution_required": False,
             "credit": f"{h.get('user', '?')} / Pixabay", "tags": h.get("tags", "")} for h in hits]


def fetch(source, query, transparent, count, list_only):
    search = search_commons if source == "commons" else search_pixabay
    folder = FOLDERS[source]
    out = os.path.join(PROJECT, "library", folder)
    if list_only:
        return [{k: v for k, v in h.items() if k != "urls"} for h in search(query, transparent, count)[:count]]
    have = sum(1 for n in os.listdir(out) if n.endswith((".png", ".jpg"))) if os.path.isdir(out) else 0
    if have + count > MAX_IN_FOLDER:
        raise SystemExit(f"library/{folder} đã có {have} ảnh (giới hạn {MAX_IN_FOLDER}); dùng ảnh có sẵn hoặc nhờ người dùng dọn bớt.")
    result, skipped, blocked = [], [], False  # mọi ảnh bị bỏ đều phải có lý do, không bao giờ trả rỗng im lặng
    for hit in search(query, transparent, count):
        if blocked or len(result) >= count:
            break
        base = f"{slug(query)}-{hit['id']}"
        old = next((base + x for x in (".png", ".jpg") if os.path.exists(os.path.join(out, base + x))), None)
        data = None
        if old:
            with open(os.path.join(out, old), "rb") as f:
                data = f.read()
        else:
            for url in hit["urls"]:  # bản đầu quá 2 MB hoặc lỗi thì thử bản sau
                if not url:
                    continue
                if not allowed(url):
                    skipped.append(f"{hit['id']}: máy chủ không nằm trong danh sách cho phép ({urllib.parse.urlparse(url).hostname})")
                    continue
                try:
                    data = get(url, MAX_BYTES)
                    break
                except urllib.error.HTTPError as ex:
                    skipped.append(f"{hit['id']}: máy chủ ảnh trả HTTP {ex.code}")
                    if ex.code in (403, 429):  # đang bị giới hạn/chặn: dừng, không gọi tiếp
                        blocked = True
                        break
                except (ValueError, urllib.error.URLError) as ex:
                    skipped.append(f"{hit['id']}: {getattr(ex, 'reason', ex)}")
        info = image_info(data) if data else None
        if not info:
            if data:
                skipped.append(f"{hit['id']}: không phải ảnh PNG/JPG")
            continue
        if transparent and source == "commons" and not info[1]:
            skipped.append(f"{hit['id']}: ảnh không có nền trong suốt")
            continue
        name = old or base + info[0]
        if not old:
            os.makedirs(out, exist_ok=True)
            with open(os.path.join(out, name), "wb") as f:
                f.write(data)
            with open(os.path.join(out, "sources.md"), "a", encoding="utf-8") as f:
                f.write(f"- {name} | tác giả: {hit['author']} | {hit['page']} | {hit['license']}{' (BẮT BUỘC ghi công)' if hit['attribution_required'] else ''}\n")
        result.append({"file": f"library/{folder}/{name}", "transparent": info[1], "bytes": len(data), "reused": bool(old),
                       **{k: hit[k] for k in ("author", "page", "license", "attribution_required", "credit", "tags")}})
    if skipped:
        report = "Đã bỏ qua:\n  " + "\n  ".join(skipped[-8:]) + ("\nMáy chủ đang giới hạn: dừng, đợi một lúc, không tìm cách vượt." if blocked else "")
        if not result:
            raise SystemExit("Không tải được ảnh nào. " + report)
        print(report, file=sys.stderr)
    return result


def selftest():
    assert allowed("https://cdn.pixabay.com/photo/a.png") and allowed("https://upload.wikimedia.org/a/b.jpg")
    assert not allowed("http://upload.wikimedia.org/a.png") and not allowed("https://pixabay.com.evil.test/a.png")
    assert not allowed("https://evil.test/?u=pixabay.com") and not allowed("file:///c:/x")
    assert slug("../../Mango Fruit!") == "mango-fruit"
    for good in ("pd", "pd-old-100", "cc0", "cc-by-4.0", "cc-by-2.5-es", "cc-by-3.0"):
        assert OK_LICENSE.match(good), good
    for bad in ("cc-by-sa-4.0", "cc-by-nc-2.0", "cc-by-nd-4.0", "cc-by-nc", "gfdl", "", "fair use", "cc-sa-1.0"):
        assert not OK_LICENSE.match(bad), bad

    def page(i, code, artist, restrict=""):
        meta = {"License": {"value": code}, "Artist": {"value": artist}, "Restrictions": {"value": restrict}}
        return {"pageid": i, "index": 10 - i, "title": "File:x.jpg", "imageinfo": [{"mime": "image/jpeg", "extmetadata": meta}]}

    got = commons_hits([page(1, "cc-by-4.0", "<a href=x>An &amp; B</a>"), page(2, "cc-by-sa-4.0", "x"), page(3, "cc-by-4.0", ""),
                        page(4, "pd", ""), page(5, "cc0", "y", "trademarked")])
    assert [h["id"] for h in got] == [4, 1] and got[1]["credit"].startswith("An & B /") and not got[0]["attribution_required"]
    png = lambda color: b"\x89PNG\r\n\x1a\n" + b"\0" * 17 + bytes([color]) + b"\0" * 5
    assert image_info(png(6)) == (".png", True) and image_info(png(2)) == (".png", False)
    assert image_info(b"\xff\xd8\xff\xe0....") == (".jpg", False)
    assert image_info(b"<html>") is None
    assert allowed("https://thumb.wikimedia.org/a/960px-b.jpg")  # ảnh thu nhỏ của Commons ở máy chủ này
    # ảnh bị bỏ hết thì phải báo lý do, không được trả danh sách rỗng
    real = globals()["search_commons"]
    globals()["search_commons"] = lambda *a: [{"id": 7, "urls": ["https://cdn.example.test/a.jpg"]}]
    try:
        fetch("commons", "selftest-khong-tai-gi", False, 1, False)
        raise AssertionError("phải báo lỗi")
    except SystemExit as ex:
        assert "cdn.example.test" in str(ex)
    finally:
        globals()["search_commons"] = real
    print("selftest ok")


def main():
    for s in (sys.stdout, sys.stderr):
        s.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--source", choices=sorted(FOLDERS), default="commons")
    ap.add_argument("--query", help="Từ khoá tiếng Anh")
    ap.add_argument("--transparent", action="store_true", help="Cần ảnh nền trong suốt")
    ap.add_argument("--count", type=int, default=1)
    ap.add_argument("--list", action="store_true", help="Chỉ liệt kê kết quả, không tải")
    ap.add_argument("--selftest", action="store_true")
    a = ap.parse_args()
    if a.selftest:
        return selftest()
    if not a.query or not 1 <= a.count <= MAX_COUNT:
        raise SystemExit(f"Cần --query, và --count từ 1 đến {MAX_COUNT}")
    print(json.dumps(fetch(a.source, a.query, a.transparent, a.count, a.list), ensure_ascii=False))


if __name__ == "__main__":
    main()
