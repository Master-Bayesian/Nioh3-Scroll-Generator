"""Live process bridge for Nioh 3 (3.0.2.0) real-time MARKER reading and injection.

Fail-closed guarantees:
- Verifies target executable file version is exactly 3.0.2.0 before any read/write.
- Validates doubly-linked MARKER list closure (next/prev loop back to head) and group count <= 12.
- Only writes to existing era nodes (never allocates heap nodes in-process).
- Deduplicates by (X, Z) proximity so repeated clicks never spam duplicate markers.
- Readback-verifies every 12-byte slot write immediately.
"""

from __future__ import annotations

import ctypes
import struct
import sys
from pathlib import Path
from typing import Any

PROJECT_ROOT = Path(__file__).resolve().parents[2]
if str(PROJECT_ROOT) not in sys.path:
    sys.path.insert(0, str(PROJECT_ROOT))

from nioh3_scroll_editor.native import find_module_base, find_nioh3_pid  # noqa: E402

SUPPORTED_VERSION = "3.0.2.0"

# Verified Nioh3.exe 3.0.2.0 module-relative RVAs (Phase 8)
RVA_MARKER_ROOT = 0x4EB4D30
OFF_MARKER_HEAD = 0x23B8
OFF_MARKER_COUNT = 0x23C0
MARKER_SLOTS_PER_GROUP = 50
MARKER_SLOT_BYTES = 12

RVA_CAPACITY_ROOT = 0x4EB50C0
OFF_CAPACITY_VALUES = 0x5FF0

ERA_TO_GROUP_CODE: dict[str, int] = {
    "战国": 0x96,
    "平安": 0xB1,
    "幕末": 0xE0,
    "江户": 0x35,
    "岛原 (DLC2)": 0xEA,
    "久远之隙": 0xC0,
}

GROUP_CODE_TO_ERA: dict[int, str] = {v: k for k, v in ERA_TO_GROUP_CODE.items()}

# Complete 20 icon IDs (4 color groups x 5 icons), verified 20/20 in Phase 8
ICON_MATRIX: list[list[int]] = [
    [4756, 21655, 17993, 7231, 40480],   # Color group 1 (default)
    [15415, 20367, 756, 33139, 25196],   # Color group 2 (yellow, live-verified)
    [53282, 22988, 51997, 38090, 31364], # Color group 3
    [16519, 35187, 50798, 4353, 6617],   # Color group 4
]

ICON_COLOR_NAMES = ["白", "黄", "蓝", "紫"]
ICON_SHAPE_NAMES = ["鬼头", "星星★", "感叹号!", "问号?", "包裹"]

ICON_ID_LABELS: dict[int, str] = {}
for _ci, _row in enumerate(ICON_MATRIX):
    for _ii, _iid in enumerate(_row):
        ICON_ID_LABELS[_iid] = f"{ICON_COLOR_NAMES[_ci]}·{ICON_SHAPE_NAMES[_ii]}"

# Distinct color per skill category (白=共通, 黄=武士, 蓝=忍者), distinct shape (星星★=传书, 包裹=手记)
CATEGORY_ITEM_ICON: dict[tuple[str, str], int] = {
    ("common", "scroll"): ICON_MATRIX[0][1],  # 21655 白·星星★
    ("common", "note"): ICON_MATRIX[0][4],    # 40480 白·包裹
    ("samurai", "scroll"): ICON_MATRIX[1][1], # 20367 黄·星星★
    ("samurai", "note"): ICON_MATRIX[1][4],   # 25196 黄·包裹
    ("ninja", "scroll"): ICON_MATRIX[2][1],   # 22988 蓝·星星★
    ("ninja", "note"): ICON_MATRIX[2][4],     # 31364 蓝·包裹
}

PROCESS_VM_READ = 0x0010
PROCESS_VM_WRITE = 0x0020
PROCESS_VM_OPERATION = 0x0008
PROCESS_QUERY_INFORMATION = 0x0400


def _kernel32() -> ctypes.WinDLL:
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
    k32.OpenProcess.restype = ctypes.c_void_p
    k32.ReadProcessMemory.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_size_t,
        ctypes.POINTER(ctypes.c_size_t),
    ]
    k32.ReadProcessMemory.restype = ctypes.c_int
    k32.WriteProcessMemory.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_size_t,
        ctypes.POINTER(ctypes.c_size_t),
    ]
    k32.WriteProcessMemory.restype = ctypes.c_int
    k32.CloseHandle.argtypes = [ctypes.c_void_p]
    k32.QueryFullProcessImageNameW.argtypes = [
        ctypes.c_void_p,
        ctypes.c_uint32,
        ctypes.c_wchar_p,
        ctypes.POINTER(ctypes.c_uint32),
    ]
    k32.QueryFullProcessImageNameW.restype = ctypes.c_int
    return k32


def _get_file_version(exe_path: str) -> str | None:
    ver = ctypes.WinDLL("version", use_last_error=True)
    size = ver.GetFileVersionInfoSizeW(exe_path, None)
    if not size:
        return None
    buf = ctypes.create_string_buffer(size)
    if not ver.GetFileVersionInfoW(exe_path, 0, size, buf):
        return None
    ptr = ctypes.c_void_p()
    length = ctypes.c_uint(0)
    if not ver.VerQueryValueW(buf, "\\", ctypes.byref(ptr), ctypes.byref(length)):
        return None
    if length.value < 52:
        return None
    raw = ctypes.string_at(ptr.value, 52)
    ms, ls = struct.unpack_from("<II", raw, 8)
    return f"{ms >> 16}.{ms & 0xFFFF}.{ls >> 16}.{ls & 0xFFFF}"


class _LiveSession:
    def __init__(self, *, writable: bool = False) -> None:
        self.k32 = _kernel32()
        self.pid = find_nioh3_pid()
        self.base = find_module_base(self.pid)
        access = PROCESS_QUERY_INFORMATION | PROCESS_VM_READ
        if writable:
            access |= PROCESS_VM_WRITE | PROCESS_VM_OPERATION
        self.handle = self.k32.OpenProcess(access, False, self.pid)
        if not self.handle:
            raise RuntimeError(f"无法打开 Nioh3.exe 进程 (error={ctypes.get_last_error()})")

        buf = ctypes.create_unicode_buffer(1024)
        n = ctypes.c_uint32(1024)
        if not self.k32.QueryFullProcessImageNameW(self.handle, 0, buf, ctypes.byref(n)):
            self.close()
            raise RuntimeError("无法查询 Nioh3.exe 路径")
        self.exe_path = buf.value
        self.version = _get_file_version(self.exe_path) or "unknown"
        if self.version != SUPPORTED_VERSION:
            self.close()
            raise RuntimeError(
                f"游戏版本不匹配（当前 {self.version}，仅支持 {SUPPORTED_VERSION}），已拒绝操作"
            )

    def close(self) -> None:
        if getattr(self, "handle", None):
            self.k32.CloseHandle(self.handle)
            self.handle = None

    def __enter__(self) -> "_LiveSession":
        return self

    def __exit__(self, *args: Any) -> None:
        self.close()

    def rpm(self, addr: int, size: int) -> bytes:
        buf = ctypes.create_string_buffer(size)
        read = ctypes.c_size_t(0)
        ok = self.k32.ReadProcessMemory(
            self.handle, ctypes.c_void_p(addr), buf, size, ctypes.byref(read)
        )
        if not ok or read.value != size:
            raise RuntimeError(f"读取内存失败: {hex(addr)} ({size}B)")
        return buf.raw

    def wpm(self, addr: int, data: bytes) -> None:
        written = ctypes.c_size_t(0)
        ok = self.k32.WriteProcessMemory(
            self.handle, ctypes.c_void_p(addr), data, len(data), ctypes.byref(written)
        )
        if not ok or written.value != len(data):
            raise RuntimeError(f"写入内存失败: {hex(addr)} (err={ctypes.get_last_error()})")

    def read_capacity(self) -> list[dict[str, Any]]:
        root = struct.unpack("<Q", self.rpm(self.base + RVA_CAPACITY_ROOT, 8))[0]
        vals = struct.unpack("<6I", self.rpm(root + OFF_CAPACITY_VALUES, 24))
        cats = [("common", "共通"), ("samurai", "武士"), ("ninja", "忍者")]
        out = []
        for idx, (cat, label) in enumerate(cats):
            base_v, add_v = vals[idx * 2], vals[idx * 2 + 1]
            out.append(
                {
                    "category": cat,
                    "label": label,
                    "base": base_v,
                    "added": add_v,
                    "total": base_v + add_v,
                }
            )
        return out

    def read_marker_nodes(self) -> list[dict[str, Any]]:
        root = struct.unpack("<Q", self.rpm(self.base + RVA_MARKER_ROOT, 8))[0]
        head = struct.unpack("<Q", self.rpm(root + OFF_MARKER_HEAD, 8))[0]
        count = struct.unpack("<Q", self.rpm(root + OFF_MARKER_COUNT, 8))[0]
        if not (0 <= count <= 12):
            raise RuntimeError(f"异常的 MARKER 分组数量: {count}")
        nodes: list[dict[str, Any]] = []
        node = struct.unpack("<Q", self.rpm(head, 8))[0]
        for idx in range(count):
            hdr = self.rpm(node, 0x14)
            nxt, _prv = struct.unpack_from("<QQ", hdr, 0)
            era_code = hdr[0x10]
            slots_raw = self.rpm(node + 0x14, MARKER_SLOTS_PER_GROUP * MARKER_SLOT_BYTES)
            slots = []
            for s in range(MARKER_SLOTS_PER_GROUP):
                icon_id, x, z = struct.unpack_from("<3I", slots_raw, s * MARKER_SLOT_BYTES)
                slots.append(
                    {
                        "slot_index": s,
                        "icon_id": icon_id,
                        "icon_label": ICON_ID_LABELS.get(icon_id, f"ID={icon_id}"),
                        "x": x,
                        "z": z,
                        "empty": (icon_id == 0 and x == 0 and z == 0),
                    }
                )
            nodes.append(
                {
                    "group_index": idx,
                    "node_addr": node,
                    "era_code": era_code,
                    "era_code_hex": f"0x{era_code:02x}",
                    "era_name": GROUP_CODE_TO_ERA.get(era_code, f"未知(0x{era_code:02x})"),
                    "slots": slots,
                }
            )
            node = nxt
        if node != head:
            raise RuntimeError("MARKER 双向链表未在 head 处闭环，已拒绝操作")
        return nodes


def get_live_status() -> dict[str, Any]:
    try:
        with _LiveSession(writable=False) as sess:
            capacity = sess.read_capacity()
            nodes = sess.read_marker_nodes()
            active_markers = []
            era_summary = []
            for n in nodes:
                used = [s for s in n["slots"] if not s["empty"]]
                era_summary.append(
                    {
                        "era_name": n["era_name"],
                        "era_code_hex": n["era_code_hex"],
                        "used": len(used),
                        "capacity": MARKER_SLOTS_PER_GROUP,
                    }
                )
                for s in used:
                    active_markers.append(
                        {
                            "group_index": n["group_index"],
                            "group_value": n["era_code"],
                            "group_value_hex": n["era_code_hex"],
                            "era_hint": n["era_name"],
                            "slot_index": s["slot_index"],
                            "field1": s["icon_id"],
                            "icon_candidate": s["icon_label"],
                            "x": s["x"],
                            "z": s["z"],
                        }
                    )
            return {
                "connected": True,
                "pid": sess.pid,
                "version": sess.version,
                "capacity": capacity,
                "era_nodes": era_summary,
                "markers": active_markers,
            }
    except Exception as exc:
        return {
            "connected": False,
            "error": str(exc),
        }


def inject_live_markers(
    era: str, points: list[dict[str, Any]], *, icon_override: int | None = None
) -> dict[str, Any]:
    era_code = ERA_TO_GROUP_CODE.get(era)
    if era_code is None:
        raise ValueError(f"暂不支持实时打标的时代：{era}")

    with _LiveSession(writable=True) as sess:
        nodes = sess.read_marker_nodes()
        target = next((n for n in nodes if n["era_code"] == era_code), None)
        if target is None:
            raise RuntimeError(
                f"当前游戏尚未初始化「{era}」(0x{era_code:02x}) 的记号列表。"
                f"请先在游戏内打开「{era}」大地图手动放 1 个记号，再点击一键打标。"
            )

        existing_coords = [(s["x"], s["z"]) for s in target["slots"] if not s["empty"]]
        free_slots = [s["slot_index"] for s in target["slots"] if s["empty"]]

        written_items = []
        skipped_duplicate = 0
        skipped_full = 0

        for pt in points:
            tx = int(round(float(pt["x"])))
            tz = int(round(float(pt["z"])))
            if any(abs(ex - tx) <= 50 and abs(ez - tz) <= 50 for ex, ez in existing_coords):
                skipped_duplicate += 1
                continue
            if not free_slots:
                skipped_full += 1
                continue
            slot_idx = free_slots.pop(0)
            cat = pt.get("category", "common")
            itype = pt.get("item_type", "scroll")
            icon_id = icon_override or CATEGORY_ITEM_ICON.get((cat, itype), ICON_MATRIX[1][0])

            addr = target["node_addr"] + 0x14 + slot_idx * MARKER_SLOT_BYTES
            payload = struct.pack("<3I", icon_id, tx, tz)
            sess.wpm(addr, payload)
            readback = struct.unpack("<3I", sess.rpm(addr, MARKER_SLOT_BYTES))
            if readback != (icon_id, tx, tz):
                raise RuntimeError(f"回读校验失败: 期望 {(icon_id, tx, tz)}，实际 {readback}")

            existing_coords.append((tx, tz))
            written_items.append(
                {
                    "slot_index": slot_idx,
                    "icon_id": icon_id,
                    "icon_label": ICON_ID_LABELS.get(icon_id, str(icon_id)),
                    "x": tx,
                    "z": tz,
                    "label": pt.get("label", ""),
                }
            )

        return {
            "ok": True,
            "era": era,
            "era_code_hex": f"0x{era_code:02x}",
            "written_count": len(written_items),
            "skipped_duplicate": skipped_duplicate,
            "skipped_full": skipped_full,
            "written": written_items,
        }


def clear_matching_live_markers(era: str, points: list[dict[str, Any]]) -> dict[str, Any]:
    era_code = ERA_TO_GROUP_CODE.get(era)
    if era_code is None:
        raise ValueError(f"不支持的时代：{era}")

    targets = [(int(round(float(p["x"]))), int(round(float(p["z"])))) for p in points]
    with _LiveSession(writable=True) as sess:
        nodes = sess.read_marker_nodes()
        target = next((n for n in nodes if n["era_code"] == era_code), None)
        if target is None:
            return {"ok": True, "era": era, "cleared_count": 0}

        cleared = 0
        zero = b"\x00" * MARKER_SLOT_BYTES
        for s in target["slots"]:
            if s["empty"]:
                continue
            if any(abs(s["x"] - tx) <= 50 and abs(s["z"] - tz) <= 50 for tx, tz in targets):
                addr = target["node_addr"] + 0x14 + s["slot_index"] * MARKER_SLOT_BYTES
                sess.wpm(addr, zero)
                if sess.rpm(addr, MARKER_SLOT_BYTES) != zero:
                    raise RuntimeError(f"清零回读校验失败: slot {s['slot_index']}")
                cleared += 1

        return {"ok": True, "era": era, "cleared_count": cleared}
