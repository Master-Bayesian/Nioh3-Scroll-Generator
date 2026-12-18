"""Standalone local HTTP server for the Nioh 3 Skill Capacity Demo (read-only)."""

from __future__ import annotations

import argparse
import hashlib
import json
import threading
import webbrowser
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

from decoder import (
    DEMO_ROOT,
    analyze_decrypted_save,
    analyze_save_path,
    decrypt_save_bytes,
    discover_local_saves,
    load_catalog,
)
from live_bridge import (
    clear_matching_live_markers,
    get_live_status,
    inject_live_markers,
)

INDEX_PATH = DEMO_ROOT / "index.html"
MAPS_DIR = DEMO_ROOT / "maps"
ICON_PATH = DEMO_ROOT.parents[1] / "assets" / "nioh3-scroll-generator-icon.png"
MAP_CALIBRATION_PATH = DEMO_ROOT / "data" / "map_calibration.json"
CATALOG_CACHE: dict[str, Any] = load_catalog()
MAP_CALIBRATION_CACHE: dict[str, Any] = (
    json.loads(MAP_CALIBRATION_PATH.read_text(encoding="utf-8"))
    if MAP_CALIBRATION_PATH.is_file()
    else {"eras": {}, "regions": []}
)


class CapacityDemoHandler(BaseHTTPRequestHandler):
    server_version = "Nioh3CapacityDemo/0.1"

    def log_message(self, format: str, *args: Any) -> None:
        return

    def _send_json(self, status: int, payload: Any) -> None:
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _send_html(self, html_bytes: bytes) -> None:
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(html_bytes)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(html_bytes)

    def do_GET(self) -> None:
        path = self.path.split("?", 1)[0]
        if path in ("/", "/index.html"):
            self._send_html(INDEX_PATH.read_bytes())
            return
        if path == "/assets/icon.png" and ICON_PATH.is_file():
            body = ICON_PATH.read_bytes()
            self.send_response(HTTPStatus.OK)
            self.send_header("Content-Type", "image/png")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "max-age=3600")
            self.end_headers()
            self.wfile.write(body)
            return
        if path == "/api/saves":
            self._send_json(HTTPStatus.OK, {"saves": discover_local_saves()})
            return
        if path == "/api/map-config":
            self._send_json(HTTPStatus.OK, MAP_CALIBRATION_CACHE)
            return
        if path.startswith("/maps/") and path.endswith(".jpg"):
            fname = Path(path).name
            fpath = (MAPS_DIR / fname).resolve()
            if fpath.parent == MAPS_DIR.resolve() and fpath.is_file():
                body = fpath.read_bytes()
                self.send_response(HTTPStatus.OK)
                self.send_header("Content-Type", "image/jpeg")
                self.send_header("Content-Length", str(len(body)))
                self.send_header("Cache-Control", "max-age=3600")
                self.end_headers()
                self.wfile.write(body)
                return
            self._send_json(HTTPStatus.NOT_FOUND, {"error": "Map image not found"})
            return
        if path == "/api/live/status":
            self._send_json(HTTPStatus.OK, get_live_status())
            return
        if path == "/api/health":
            self._send_json(HTTPStatus.OK, {"ok": True, "live_supported": True})
            return
        self._send_json(HTTPStatus.NOT_FOUND, {"error": "Not found"})

    def do_POST(self) -> None:
        path = self.path.split("?", 1)[0]
        length = int(self.headers.get("Content-Length", "0"))
        if length <= 0 or length > 20 * 1024 * 1024:
            self._send_json(HTTPStatus.BAD_REQUEST, {"error": "Invalid request body size"})
            return
        raw = self.rfile.read(length)

        try:
            if path == "/api/analyze-path":
                req = json.loads(raw.decode("utf-8"))
                target = Path(req.get("path", ""))
                if not target.is_file():
                    self._send_json(
                        HTTPStatus.NOT_FOUND, {"error": f"找不到文件：{target}"}
                    )
                    return
                result = analyze_save_path(target, catalog=CATALOG_CACHE)
                self._send_json(HTTPStatus.OK, result)
                return

            if path == "/api/analyze-upload":
                file_name = self.headers.get("X-File-Name", "SAVEDATA.BIN")
                try:
                    file_name = bytes(file_name, "latin-1").decode("utf-8")
                except Exception:
                    pass
                sha = hashlib.sha256(raw).hexdigest()
                blob = decrypt_save_bytes(raw)
                result = analyze_decrypted_save(
                    blob,
                    source_name=file_name,
                    file_sha256=sha,
                    catalog=CATALOG_CACHE,
                )
                self._send_json(HTTPStatus.OK, result)
                return

            if path == "/api/live/mark":
                req = json.loads(raw.decode("utf-8"))
                era = req.get("era", "")
                points = req.get("points", [])
                icon_override = req.get("icon_override")
                res = inject_live_markers(era, points, icon_override=icon_override)
                res["live_status"] = get_live_status()
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/api/live/clear":
                req = json.loads(raw.decode("utf-8"))
                era = req.get("era", "")
                points = req.get("points", [])
                res = clear_matching_live_markers(era, points)
                res["live_status"] = get_live_status()
                self._send_json(HTTPStatus.OK, res)
                return

            self._send_json(HTTPStatus.NOT_FOUND, {"error": "Not found"})
        except Exception as exc:
            self._send_json(HTTPStatus.BAD_REQUEST, {"error": str(exc)})


def main() -> None:
    parser = argparse.ArgumentParser(description="Nioh 3 Skill Capacity Demo Server")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--no-browser", action="store_true")
    args = parser.parse_args()

    httpd = ThreadingHTTPServer((args.host, args.port), CapacityDemoHandler)
    url = f"http://{args.host}:{args.port}/"
    print(f"Nioh 3 Skill Capacity Demo running at {url} (read-only)")
    if not args.no_browser:
        threading.Timer(0.6, lambda: webbrowser.open(url)).start()
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        httpd.server_close()


if __name__ == "__main__":
    main()
