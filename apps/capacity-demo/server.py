"""Standalone local HTTP server for the Nioh 3 Skill Capacity Demo."""

from __future__ import annotations

import argparse
import ctypes
import live_bridge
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
    grant_map_point_native,
    inject_live_markers,
)

SHUTTING_DOWN = threading.Event()
INDEX_PATH = DEMO_ROOT / "index.html"
MAPS_DIR = DEMO_ROOT / "maps"
_BUNDLED_ICON = DEMO_ROOT / "assets" / "nioh3-scroll-generator-icon.png"
_REPO_ICON = (
    DEMO_ROOT.parents[1] / "assets" / "nioh3-scroll-generator-icon.png"
    if len(DEMO_ROOT.parents) >= 2
    else _BUNDLED_ICON
)
ICON_PATH = _BUNDLED_ICON if _BUNDLED_ICON.is_file() else _REPO_ICON
MAP_CALIBRATION_PATH = DEMO_ROOT / "data" / "map_calibration.json"
CATALOG_CACHE: dict[str, Any] = load_catalog()
MAP_POINTS_LIST: list[dict[str, Any]] = CATALOG_CACHE.get("map_points", [])
MAP_POINTS_BY_OID: dict[int, dict[str, Any]] = {
    int(p["object_id"]): p for p in MAP_POINTS_LIST
}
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

    def _dispatch(self, handler) -> None:
        port = self.server.server_port
        hosts = self.headers.get_all("Host", [])
        if len(hosts) != 1 or hosts[0].lower() not in (f"127.0.0.1:{port}", f"localhost:{port}"):
            self._send_json(403, {"error": "仅允许本机访问"})
            return
        try:
            handler()
        except live_bridge.LiveError as exc:
            self._send_json(400, {"error": str(exc)})
        except (ConnectionError, TimeoutError):
            self.close_connection = True
        except Exception:
            self._send_json(400, {"error": "操作失败，请检查存档、游戏状态和访问权限。"})

    def do_GET(self) -> None:
        self._dispatch(self._get)

    def do_POST(self) -> None:
        self._dispatch(self._post)

    def _get(self) -> None:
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
            self._send_json(HTTPStatus.NOT_FOUND, {"error": "未找到地图"})
            return
        if path == "/api/live/status":
            self._send_json(HTTPStatus.OK, get_live_status(MAP_POINTS_LIST))
            return
        if path == "/api/health":
            self._send_json(HTTPStatus.OK, {"ok": True, "live_supported": True})
            return
        self._send_json(HTTPStatus.NOT_FOUND, {"error": "未找到页面"})

    def _post(self) -> None:
        path = self.path.split("?", 1)[0]
        if self.headers.get("X-Nioh3-Client") != "capacity-helper":
            self._send_json(HTTPStatus.FORBIDDEN, {"error": "请求未授权"})
            return
        origins = self.headers.get_all("Origin")
        if origins is not None:
            port = self.server.server_address[1]
            allowed = {f"http://127.0.0.1:{port}", f"http://localhost:{port}"}
            if len(origins) != 1 or origins[0] not in allowed:
                self._send_json(HTTPStatus.FORBIDDEN, {"error": "禁止跨站请求"})
                return
        lengths = self.headers.get_all("Content-Length", [])
        if (len(lengths) != 1 or not lengths[0].isascii() or not lengths[0].isdigit()
                or len(lengths[0]) > 10 or "Transfer-Encoding" in self.headers):
            self._send_json(400, {"error": "请求长度无效"})
            return
        length = int(lengths[0])
        if length <= 0 or length > 20 * 1024 * 1024:
            self._send_json(HTTPStatus.BAD_REQUEST, {"error": "请求大小无效"})
            return
        raw = self.rfile.read(length)

        if len(raw) != length:
            raise ValueError
        if path == "/api/analyze-path":
            requested = json.loads(raw).get("path")
            if requested not in {entry["path"] for entry in discover_local_saves()}:
                self._send_json(403, {"error": "仅可读取自动发现的本机存档"})
                return
            self._send_json(200, analyze_save_path(Path(requested), catalog=CATALOG_CACHE))
            return
        if path == "/api/analyze-upload":
            result = analyze_decrypted_save(
                decrypt_save_bytes(raw), source_name="SAVEDATA.BIN",
                file_sha256=hashlib.sha256(raw).hexdigest(), catalog=CATALOG_CACHE,
            )
            self._send_json(200, result)
            return
        if path not in ("/api/live/mark", "/api/live/clear", "/api/live/grant-point"):
            self._send_json(404, {"error": "请求不存在"})
            return
        if SHUTTING_DOWN.is_set():
            self._send_json(503, {"error": "助手正在关闭"})
            return
        req = json.loads(raw)
        grant = path.endswith("/grant-point")
        key = "object_id" if grant else "object_ids"
        if not isinstance(req, dict) or set(req) != {key, "expected_session"}:
            raise ValueError
        expected = req["expected_session"]
        if (not isinstance(expected, dict)
                or set(expected) != {"pid", "capacity", "bag_notes", "picked_ids"}
                or type(expected["pid"]) is not int or expected["pid"] <= 0
                or not isinstance(expected["capacity"], list) or len(expected["capacity"]) != 3
                or not isinstance(expected["bag_notes"], dict)
                or set(expected["bag_notes"]) != {"common", "samurai", "ninja"}
                or any(type(v) is not int or v < 0 for v in expected["bag_notes"].values())
                or not isinstance(expected["picked_ids"], list)
                or any(type(i) is not int or i not in MAP_POINTS_BY_OID for i in expected["picked_ids"])):
            raise ValueError
        exp_cap = {}
        for row in expected["capacity"]:
            if (not isinstance(row, list) or len(row) != 3
                    or row[0] not in ("common", "samurai", "ninja")
                    or type(row[1]) is not int or type(row[2]) is not int):
                raise ValueError
            exp_cap[row[0]] = (row[1], row[2])
        if set(exp_cap) != {"common", "samurai", "ninja"}:
            raise ValueError
        ids = [req[key]] if grant else req[key]
        if (not isinstance(ids, list) or not 1 <= len(ids) <= len(MAP_POINTS_BY_OID)
                or any(type(i) is not int or i not in MAP_POINTS_BY_OID for i in ids)
                or len(set(ids)) != len(ids)):
            raise ValueError
        points = [MAP_POINTS_BY_OID[i] for i in ids]
        pt = points[0]
        if any(p["era"] != pt["era"] for p in points):
            raise ValueError
        with live_bridge._LIVE_WRITE_LOCK:
            if SHUTTING_DOWN.is_set():
                self._send_json(503, {"error": "助手正在关闭"})
                return
            live_now = get_live_status(MAP_POINTS_LIST)
            if not live_now.get("connected") or live_now.get("pid") != expected["pid"]:
                self._send_json(409, {"error": "游戏会话已变化，请刷新后再操作"})
                return
            cur_cap = {c["category"]: (c["base"], c["added"]) for c in live_now.get("capacity", [])}
            if (cur_cap != exp_cap
                    or live_now.get("bag_notes") != expected["bag_notes"]
                    or set(live_now.get("live_picked_ids", [])) != set(expected["picked_ids"])):
                self._send_json(409, {"error": "检测到游戏内已切换存档或进度变化，请先刷新后再操作"})
                return
            if grant:
                res = grant_map_point_native(ids[0], int(pt["item_id"], 16),
                                             int(pt.get("count", 1)), int(pt["mask_bit"]))
                res["item_name"] = pt.get("item_name", "")
            else:
                action = inject_live_markers if path.endswith("/mark") else clear_matching_live_markers
                res = action(pt["era"], points)
        res["live_status"] = get_live_status(MAP_POINTS_LIST)
        self._send_json(200, res)


def _drain_writes(*_args) -> None:
    SHUTTING_DOWN.set()
    with live_bridge._LIVE_WRITE_LOCK:
        pass


def _bind_server(host: str, preferred_port: int) -> ThreadingHTTPServer:
    if host != "127.0.0.1":
        raise ValueError("仅允许绑定本机地址")
    if preferred_port == 0:
        return ThreadingHTTPServer((host, 0), CapacityDemoHandler)
    for port in range(preferred_port, preferred_port + 20):
        try:
            return ThreadingHTTPServer((host, port), CapacityDemoHandler)
        except OSError:
            continue
    return ThreadingHTTPServer((host, 0), CapacityDemoHandler)


def main() -> None:
    parser = argparse.ArgumentParser(description="Nioh 3 Skill Capacity Helper")
    parser.add_argument("--host", default="127.0.0.1", choices=["127.0.0.1"])
    parser.add_argument("--port", type=int, default=0)
    parser.add_argument("--server-only", action="store_true", help="Run HTTP server without native desktop window")
    parser.add_argument("--no-browser", action="store_true")
    args = parser.parse_args()

    preferred_port = args.port if args.port > 0 else (8765 if args.server_only else 0)
    httpd = _bind_server(args.host, preferred_port)
    actual_port = httpd.server_address[1]
    url = f"http://{args.host}:{actual_port}/"

    if args.server_only:
        print(f"仁王3 技能容量查漏助手服务已启动：{url}")
        if not args.no_browser:
            threading.Timer(0.6, lambda: webbrowser.open(url)).start()
        try:
            httpd.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            _drain_writes()
            httpd.server_close()
        return

    server_thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    server_thread.start()
    try:
        import webview

        class _WindowApi:
            def __init__(self) -> None:
                self._win: Any = None
                self._maximized = False

            def bind(self, win: Any) -> None:
                self._win = win

            def open_external(self, url: str) -> bool:
                if not isinstance(url, str) or url not in (
                    "https://qm.qq.com/cgi-bin/qm/qr?k=0qS7eJtELBBcN8_ne4B7qG-c63Ze6pIo&jump_from=webapi&authKey=OMNXRYe8Ns3exbv9xiDr6HOQca3C/F+f5dVguJS7d2NFCf5URf308buzPfPXaf2G",
                    "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator",
                ):
                    return False
                return webbrowser.open(url, new=2)

            def minimize(self) -> None:
                if self._win is not None:
                    self._win.minimize()

            def toggle_maximize(self) -> None:
                if self._win is None:
                    return
                if self._maximized:
                    self._win.restore()
                    self._maximized = False
                else:
                    self._win.maximize()
                    self._maximized = True

            def close(self) -> None:
                if self._win is not None:
                    self._win.destroy()

        win_api = _WindowApi()
        window = webview.create_window(
            "仁王3 技能容量查漏助手",
            url,
            width=1360,
            height=860,
            min_size=(1120, 720),
            frameless=True,
            easy_drag=False,
            js_api=win_api,
            background_color="#e5e9f0",
        )
        win_api.bind(window)
        window.events.closing += _drain_writes
        webview.start(gui="edgechromium")
    except Exception:
        opened = not args.no_browser and webbrowser.open(url)
        hint = "已切换至浏览器，使用结束后点击确定关闭服务。" if opened else "请安装 WebView2 后重试。"
        ctypes.windll.user32.MessageBoxW(None, "桌面窗口启动失败。" + hint, "仁王3 技能容量查漏助手", 0x30)
    finally:
        _drain_writes()
        httpd.shutdown()
        httpd.server_close()


if __name__ == "__main__":
    main()
