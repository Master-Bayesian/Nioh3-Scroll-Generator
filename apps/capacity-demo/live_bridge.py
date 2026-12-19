"""Self-contained live process bridge for Nioh 3 (3.0.2.0):
- Real-time MARKER reading, injection, and selective clearing
- Real-time capacity, bag remainder, and map-object pickup status reading
- Verified native single-point anti-duplicate grant (BuildItem + AddItem + OrMaskA)

Fail-closed guarantees:
- Strictly checks executable version == 3.0.2.0.
- Verifies five 16-byte function fingerprints and one 5-byte call before any native grant.
- Refuses duplicate grant if target object state or reward mask_bit is already set.
- Suspends process threads around 5-byte call patch & restore, flushes instruction cache,
  and verifies no thread RIP remains inside the trampoline before freeing memory.
"""

from __future__ import annotations

import ctypes
import ctypes.wintypes as wt
import math
import struct
import threading
import time
from typing import Any

def _round_coord(val: Any) -> int:
    return math.floor(float(val) + 0.5)

_LIVE_WRITE_LOCK = threading.RLock()
_WRITE_FAULT = threading.Event()
_BLOCKED_GRANT_OIDS: set[int] = set()
_SESSION_WRITTEN_MARKERS: dict[int, dict[int, tuple[int, int, int, int]]] = {}
_marker_owner = None


class LiveError(RuntimeError):
    """Safe to display to the player."""


def _owned_slots(sess, target):
    global _marker_owner
    owner = (sess.pid, sess.base, sess.ptr(sess.base + RVA_WORLD_WRAPPER))
    if owner != _marker_owner:
        _SESSION_WRITTEN_MARKERS.clear()
        _marker_owner = owner
    records = _SESSION_WRITTEN_MARKERS.setdefault(target["era_code"], {})
    for slot in target["slots"]:
        i = slot["slot_index"]
        if records.get(i) != (i, slot["icon_id"], slot["x"], slot["z"]):
            records.pop(i, None)
    return records


SUPPORTED_VERSION = "3.0.2.0"

# Verified Nioh3.exe 3.0.2.0 module-relative RVAs
RVA_MARKER_ROOT = 0x4EB4D30
OFF_MARKER_HEAD = 0x23B8
OFF_MARKER_COUNT = 0x23C0
MARKER_SLOTS_PER_GROUP = 50
MARKER_SLOT_BYTES = 12

RVA_CAPACITY_ROOT = 0x4EB50C0
OFF_CAPACITY_VALUES = 0x5FF0

RVA_WORLD_WRAPPER = 0x4EB50B8
RVA_INVENTORY_ROOT = 0x4EB4DA0

NATIVE_SITES = {
    "FindNode": 0x262434,
    "BuildItem": 0x34694C,
    "AddItem": 0x582204,
    "OrMaskA": 0xAE3D78,
    "DrainPickupQueue": 0x1390B80,
    "Call": 0x25FFF8,
}

NATIVE_HEADS = {
    "FindNode": "4c8bd949b925232284e49cf2cb4533d2",
    "BuildItem": "48895c240848896c2410488974241857",
    "AddItem": "40555356574154415541564157488dac",
    "OrMaskA": "488bc448895808488970188950105748",
    "DrainPickupQueue": "4053574883ec380f29742420488bf90f",
}

ERA_TO_GROUP_CODE: dict[str, int] = {
    "战国": 0x96,
    "平安": 0xB1,
    "幕末": 0xE0,
    "江户": 0x35,
    "岛原 (DLC2)": 0xEA,
    "久远之隙": 0xC0,
}

GROUP_CODE_TO_ERA: dict[int, str] = {v: k for k, v in ERA_TO_GROUP_CODE.items()}

ICON_MATRIX: list[list[int]] = [
    [4756, 21655, 17993, 7231, 40480],
    [15415, 20367, 756, 33139, 25196],
    [53282, 22988, 51997, 38090, 31364],
    [16519, 35187, 50798, 4353, 6617],
]
ICON_COLOR_NAMES = ["白", "黄", "蓝", "紫"]
ICON_SHAPE_NAMES = ["鬼头", "星星★", "感叹号!", "问号?", "包裹"]

ICON_ID_LABELS: dict[int, str] = {}
for _ci, _row in enumerate(ICON_MATRIX):
    for _ii, _iid in enumerate(_row):
        ICON_ID_LABELS[_iid] = f"{ICON_COLOR_NAMES[_ci]}·{ICON_SHAPE_NAMES[_ii]}"

CATEGORY_ITEM_ICON: dict[tuple[str, str], int] = {
    ("common", "scroll"): ICON_MATRIX[0][1],
    ("common", "note"): ICON_MATRIX[0][4],
    ("samurai", "scroll"): ICON_MATRIX[1][1],
    ("samurai", "note"): ICON_MATRIX[1][4],
    ("ninja", "scroll"): ICON_MATRIX[2][1],
    ("ninja", "note"): ICON_MATRIX[2][4],
}

PROCESS_VM_READ = 0x0010
PROCESS_VM_WRITE = 0x0020
PROCESS_VM_OPERATION = 0x0008
PROCESS_QUERY_INFORMATION = 0x0400

TH32CS_SNAPPROCESS = 0x00000002
TH32CS_SNAPTHREAD = 0x00000004
TH32CS_SNAPMODULE = 0x00000008
TH32CS_SNAPMODULE32 = 0x00000010
MEM_COMMIT = 0x1000
MEM_RESERVE = 0x2000
MEM_RELEASE = 0x8000
PAGE_EXECUTE_READWRITE = 0x40
THREAD_SUSPEND_RESUME = 0x0002
THREAD_GET_CONTEXT = 0x0008
CONTEXT_CONTROL = 0x00100001


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", wt.DWORD),
        ("cntUsage", wt.DWORD),
        ("th32ProcessID", wt.DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t),
        ("th32ModuleID", wt.DWORD),
        ("cntThreads", wt.DWORD),
        ("th32ParentProcessID", wt.DWORD),
        ("pcPriClassBase", wt.LONG),
        ("dwFlags", wt.DWORD),
        ("szExeFile", ctypes.c_wchar * 260),
    ]


class MODULEENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", wt.DWORD),
        ("th32ModuleID", wt.DWORD),
        ("th32ProcessID", wt.DWORD),
        ("GlblcntUsage", wt.DWORD),
        ("ProccntUsage", wt.DWORD),
        ("modBaseAddr", ctypes.c_void_p),
        ("modBaseSize", wt.DWORD),
        ("hModule", ctypes.c_void_p),
        ("szModule", ctypes.c_wchar * 256),
        ("szExePath", ctypes.c_wchar * 260),
    ]


class THREADENTRY32(ctypes.Structure):
    _fields_ = [
        ("dwSize", wt.DWORD),
        ("cntUsage", wt.DWORD),
        ("th32ThreadID", wt.DWORD),
        ("th32OwnerProcessID", wt.DWORD),
        ("tpBasePri", wt.LONG),
        ("tpDeltaPri", wt.LONG),
        ("dwFlags", wt.DWORD),
    ]


class _X64ContextMinimal(ctypes.Structure):
    _fields_ = [
        ("P1Home", ctypes.c_uint64), ("P2Home", ctypes.c_uint64), ("P3Home", ctypes.c_uint64),
        ("P4Home", ctypes.c_uint64), ("P5Home", ctypes.c_uint64), ("P6Home", ctypes.c_uint64),
        ("ContextFlags", wt.DWORD), ("MxCsr", wt.DWORD),
        ("SegCs", wt.WORD), ("SegDs", wt.WORD), ("SegEs", wt.WORD),
        ("SegFs", wt.WORD), ("SegGs", wt.WORD), ("SegSs", wt.WORD),
        ("EFlags", wt.DWORD),
        ("Dr0", ctypes.c_uint64), ("Dr1", ctypes.c_uint64), ("Dr2", ctypes.c_uint64),
        ("Dr3", ctypes.c_uint64), ("Dr6", ctypes.c_uint64), ("Dr7", ctypes.c_uint64),
        ("Rax", ctypes.c_uint64), ("Rcx", ctypes.c_uint64), ("Rdx", ctypes.c_uint64),
        ("Rbx", ctypes.c_uint64), ("Rsp", ctypes.c_uint64), ("Rbp", ctypes.c_uint64),
        ("Rsi", ctypes.c_uint64), ("Rdi", ctypes.c_uint64), ("R8", ctypes.c_uint64),
        ("R9", ctypes.c_uint64), ("R10", ctypes.c_uint64), ("R11", ctypes.c_uint64),
        ("R12", ctypes.c_uint64), ("R13", ctypes.c_uint64), ("R14", ctypes.c_uint64),
        ("R15", ctypes.c_uint64), ("Rip", ctypes.c_uint64),
        ("_pad", ctypes.c_ubyte * 1024),
    ]


def _kernel32() -> ctypes.WinDLL:
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
    k32.OpenProcess.restype = ctypes.c_void_p
    k32.ReadProcessMemory.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
    k32.ReadProcessMemory.restype = wt.BOOL
    k32.WriteProcessMemory.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
    k32.WriteProcessMemory.restype = wt.BOOL
    k32.CloseHandle.argtypes = [ctypes.c_void_p]
    k32.QueryFullProcessImageNameW.argtypes = [ctypes.c_void_p, wt.DWORD, ctypes.c_wchar_p, ctypes.POINTER(wt.DWORD)]
    k32.QueryFullProcessImageNameW.restype = wt.BOOL
    k32.CreateToolhelp32Snapshot.argtypes = [wt.DWORD, wt.DWORD]
    k32.CreateToolhelp32Snapshot.restype = ctypes.c_void_p
    k32.Process32FirstW.argtypes = [ctypes.c_void_p, ctypes.POINTER(PROCESSENTRY32W)]
    k32.Process32FirstW.restype = wt.BOOL
    k32.Process32NextW.argtypes = [ctypes.c_void_p, ctypes.POINTER(PROCESSENTRY32W)]
    k32.Process32NextW.restype = wt.BOOL
    k32.Module32FirstW.argtypes = [ctypes.c_void_p, ctypes.POINTER(MODULEENTRY32W)]
    k32.Module32FirstW.restype = wt.BOOL
    k32.Module32NextW.argtypes = [ctypes.c_void_p, ctypes.POINTER(MODULEENTRY32W)]
    k32.Module32NextW.restype = wt.BOOL
    k32.Thread32First.argtypes = [ctypes.c_void_p, ctypes.POINTER(THREADENTRY32)]
    k32.Thread32First.restype = wt.BOOL
    k32.Thread32Next.argtypes = [ctypes.c_void_p, ctypes.POINTER(THREADENTRY32)]
    k32.Thread32Next.restype = wt.BOOL
    k32.OpenThread.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
    k32.OpenThread.restype = ctypes.c_void_p
    k32.SuspendThread.argtypes = [ctypes.c_void_p]
    k32.SuspendThread.restype = wt.DWORD
    k32.ResumeThread.argtypes = [ctypes.c_void_p]
    k32.ResumeThread.restype = wt.DWORD
    k32.GetThreadContext.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    k32.GetThreadContext.restype = wt.BOOL
    k32.VirtualAllocEx.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, wt.DWORD, wt.DWORD]
    k32.VirtualAllocEx.restype = ctypes.c_void_p
    k32.VirtualFreeEx.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, wt.DWORD]
    k32.VirtualFreeEx.restype = wt.BOOL
    k32.VirtualProtectEx.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, wt.DWORD, ctypes.POINTER(wt.DWORD)]
    k32.VirtualProtectEx.restype = wt.BOOL
    k32.FlushInstructionCache.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t]
    k32.FlushInstructionCache.restype = wt.BOOL
    return k32


def find_nioh3_pid(k32: ctypes.WinDLL | None = None) -> int:
    k32 = k32 or _kernel32()
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    if not snap or snap == ctypes.c_void_p(-1).value:
        raise RuntimeError("无法枚举系统进程")
    try:
        pe = PROCESSENTRY32W()
        pe.dwSize = ctypes.sizeof(PROCESSENTRY32W)
        if k32.Process32FirstW(snap, ctypes.byref(pe)):
            while True:
                if pe.szExeFile.lower() == "nioh3.exe":
                    return int(pe.th32ProcessID)
                if not k32.Process32NextW(snap, ctypes.byref(pe)):
                    break
    finally:
        k32.CloseHandle(snap)
    raise LiveError("未运行游戏")


def find_module_base(pid: int, k32: ctypes.WinDLL | None = None) -> int:
    k32 = k32 or _kernel32()
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)
    if not snap or snap == ctypes.c_void_p(-1).value:
        raise RuntimeError("无法枚举 Nioh3.exe 模块基址")
    try:
        me = MODULEENTRY32W()
        me.dwSize = ctypes.sizeof(MODULEENTRY32W)
        if k32.Module32FirstW(snap, ctypes.byref(me)):
            while True:
                if me.szModule.lower() == "nioh3.exe":
                    return int(me.modBaseAddr)
                if not k32.Module32NextW(snap, ctypes.byref(me)):
                    break
    finally:
        k32.CloseHandle(snap)
    raise RuntimeError("未找到 Nioh3.exe 主模块")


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
        if writable and _WRITE_FAULT.is_set():
            raise LiveError("游戏线程或代码恢复异常，已停用写入。请重启游戏和助手。")
        self.k32 = _kernel32()
        self.pid = find_nioh3_pid(self.k32)
        self.base = find_module_base(self.pid, self.k32)
        access = PROCESS_QUERY_INFORMATION | PROCESS_VM_READ
        if writable:
            access |= PROCESS_VM_WRITE | PROCESS_VM_OPERATION
        self.handle = self.k32.OpenProcess(access, False, self.pid)
        if not self.handle:
            raise LiveError("无法连接游戏，请检查进程权限")

        buf = ctypes.create_unicode_buffer(1024)
        n = wt.DWORD(1024)
        if not self.k32.QueryFullProcessImageNameW(self.handle, 0, buf, ctypes.byref(n)):
            self.close()
            raise RuntimeError("无法查询 Nioh3.exe 路径")
        self.exe_path = buf.value
        self.version = _get_file_version(self.exe_path) or "unknown"
        if self.version != SUPPORTED_VERSION:
            self.close()
            raise LiveError(
                f"当前游戏版本为 {self.version}，实时功能仅支持 {SUPPORTED_VERSION}"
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
            raise RuntimeError("读取游戏数据失败")
        return buf.raw

    def wpm(self, addr: int, data: bytes) -> None:
        written = ctypes.c_size_t(0)
        ok = self.k32.WriteProcessMemory(
            self.handle, ctypes.c_void_p(addr), data, len(data), ctypes.byref(written)
        )
        if not ok or written.value != len(data):
            raise RuntimeError("写入游戏数据失败")

    def ptr(self, addr: int) -> int:
        return struct.unpack("<Q", self.rpm(addr, 8))[0]

    def read_capacity(self) -> list[dict[str, Any]]:
        root = self.ptr(self.base + RVA_CAPACITY_ROOT)
        vals = struct.unpack("<6I", self.rpm(root + OFF_CAPACITY_VALUES, 24))
        cats = [("common", "共通"), ("samurai", "武士"), ("ninja", "忍者")]
        return [
            {
                "category": cat,
                "label": label,
                "base": vals[idx * 2],
                "added": vals[idx * 2 + 1],
                "total": vals[idx * 2] + vals[idx * 2 + 1],
            }
            for idx, (cat, label) in enumerate(cats)
        ]

    def read_bag_notes(self) -> dict[str, int]:
        return self._bag_counts({0x6C68: "common", 0x133D: "samurai", 0x6CCE: "ninja"})

    def read_quantity(self, item_id: int) -> int:
        return self._bag_counts({item_id: "item"})["item"]

    def _bag_counts(self, targets: dict[int, str]) -> dict[str, int]:
        inv = self.ptr(self.base + RVA_INVENTORY_ROOT)
        data = self.ptr(inv)
        bag = self.rpm(data + 0x927D8, 1500 * 0xE8)
        out = dict.fromkeys(targets.values(), 0)
        for off in range(0, len(bag), 0xE8):
            iid = struct.unpack_from("<H", bag, off)[0]
            if iid in targets:
                flags = struct.unpack_from("<I", bag, off + 0x18)[0]
                qty = 1 if (flags & 0x800000) else struct.unpack_from("<I" if (flags & 0x200000) else "<H", bag, off + 4)[0]
                out[targets[iid]] += qty
        return out

    def read_object_states(self, target_map: dict[int, int]) -> dict[int, dict[str, Any]]:
        """Read live state and reward masks for requested object_ids -> mask_bit."""
        wrapper = self.ptr(self.base + RVA_WORLD_WRAPPER)
        manager = self.ptr(wrapper + 8)
        head, count = struct.unpack("<QQ", self.rpm(manager + 0x250, 16))
        if not 1 <= count <= 100000:
            raise RuntimeError(f"异常的地图对象数量: {count}")
        node = self.ptr(head)
        out: dict[int, dict[str, Any]] = {}
        for _ in range(count):
            if node == head:
                break
            row = self.rpm(node, 0x40)
            nxt, _prv, oid = struct.unpack_from("<QQI", row)
            if oid in target_map:
                mbit = target_map[oid]
                gmask, st_bytes, *amasks = struct.unpack_from("<I8s8I", row, 0x14)
                bit_set = bool((gmask & mbit) or any(a & mbit for a in amasks))
                st_set = any(st_bytes[1:5])
                out[oid] = {
                    "node_addr": node,
                    "picked": bool(bit_set or st_set),
                    "mask_set": bit_set,
                    "state_set": st_set,
                    "global_mask": gmask,
                }
            node = nxt
        return out

    def read_marker_nodes(self) -> list[dict[str, Any]]:
        root = self.ptr(self.base + RVA_MARKER_ROOT)
        head = self.ptr(root + OFF_MARKER_HEAD)
        count = struct.unpack("<Q", self.rpm(root + OFF_MARKER_COUNT, 8))[0]
        if not (0 <= count <= 12):
            raise RuntimeError(f"异常的 MARKER 分组数量: {count}")
        nodes: list[dict[str, Any]] = []
        node = self.ptr(head)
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
                        "icon_label": ICON_ID_LABELS.get(icon_id, "未知图标"),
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


def get_live_status(catalog_points: list[dict[str, Any]] | None = None) -> dict[str, Any]:
    if _WRITE_FAULT.is_set():
        return {"connected": False, "error": "恢复异常，请重启游戏和助手"}
    try:
        with _LiveSession(writable=False) as sess:
            capacity = sess.read_capacity()
            bag_notes = sess.read_bag_notes()
            with _LIVE_WRITE_LOCK:
                nodes = sess.read_marker_nodes()
                if _SESSION_WRITTEN_MARKERS:
                    for node in nodes:
                        _owned_slots(sess, node)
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
            live_picked_ids: list[int] = []
            if catalog_points:
                tmap = {int(p["object_id"]): int(p.get("mask_bit", 0x100)) for p in catalog_points}
                states = sess.read_object_states(tmap)
                live_picked_ids = [oid for oid, st in states.items() if st["picked"]]
            return {
                "connected": True,
                "pid": sess.pid,
                "version": sess.version,
                "capacity": capacity,
                "bag_notes": bag_notes,
                "era_nodes": era_summary,
                "markers": active_markers,
                "live_picked_ids": live_picked_ids,
            }
    except LiveError as exc:
        return {"connected": False, "error": str(exc)}
    except Exception:
        return {"connected": False, "error": "无法读取游戏，请检查权限或进入游戏后刷新"}


def inject_live_markers(
    era: str, points: list[dict[str, Any]]
) -> dict[str, Any]:
    era_code = ERA_TO_GROUP_CODE.get(era)
    if era_code is None:
        raise ValueError(f"暂不支持实时打标的时代：{era}")

    with _LIVE_WRITE_LOCK, _LiveSession(writable=True) as sess:
        nodes = sess.read_marker_nodes()
        target = next((n for n in nodes if n["era_code"] == era_code), None)
        if target is None:
            raise LiveError(
                f"当前游戏尚未初始化「{era}」的记号列表。请先在游戏内该时代大地图手动放 1 个记号，再点击一键打标。"
            )
        records = _owned_slots(sess, target)
        existing_coords = [(s["x"], s["z"]) for s in target["slots"] if not s["empty"]]
        free_slots = [s["slot_index"] for s in target["slots"] if s["empty"]]
        written_items = []
        skipped_duplicate = 0
        skipped_full = 0

        for pt in points:
            tx = _round_coord(pt["x"])
            tz = _round_coord(pt["z"])
            if any(abs(ex - tx) <= 50 and abs(ez - tz) <= 50 for ex, ez in existing_coords):
                skipped_duplicate += 1
                continue
            if not free_slots:
                skipped_full += 1
                continue
            slot_idx = free_slots.pop(0)
            cat = pt.get("category", "common")
            itype = pt.get("item_type", "scroll")
            icon_id = CATEGORY_ITEM_ICON.get((cat, itype), ICON_MATRIX[1][0])

            addr = target["node_addr"] + 0x14 + slot_idx * MARKER_SLOT_BYTES
            payload = struct.pack("<3I", icon_id, tx, tz)
            if sess.rpm(addr, MARKER_SLOT_BYTES) != bytes(MARKER_SLOT_BYTES):
                continue
            sess.wpm(addr, payload)
            if struct.unpack("<3I", sess.rpm(addr, MARKER_SLOT_BYTES)) != (icon_id, tx, tz):
                raise LiveError("写入记号回读校验失败")
            records[slot_idx] = (slot_idx, icon_id, tx, tz)
            existing_coords.append((tx, tz))
            written_items.append({"slot_index": slot_idx, "icon_id": icon_id, "x": tx, "z": tz})

        return {
            "ok": True,
            "era": era,
            "written_count": len(written_items),
            "skipped_duplicate": skipped_duplicate,
            "skipped_full": skipped_full,
        }


def clear_matching_live_markers(era: str, points: list[dict[str, Any]]) -> dict[str, Any]:
    era_code = ERA_TO_GROUP_CODE.get(era)
    if era_code is None:
        raise ValueError(f"不支持的时代：{era}")
    targets = [(_round_coord(p["x"]), _round_coord(p["z"])) for p in points]
    with _LIVE_WRITE_LOCK, _LiveSession(writable=True) as sess:
        nodes = sess.read_marker_nodes()
        target = next((n for n in nodes if n["era_code"] == era_code), None)
        if target is None:
            return {"ok": True, "era": era, "cleared_count": 0}
        records = _owned_slots(sess, target)
        cleared = 0
        zero = b"\x00" * MARKER_SLOT_BYTES
        for s in target["slots"]:
            if s["empty"]:
                continue
            i = s["slot_index"]
            if i in records and (s["x"], s["z"]) in targets:
                addr = target["node_addr"] + 0x14 + s["slot_index"] * MARKER_SLOT_BYTES
                if sess.rpm(addr, MARKER_SLOT_BYTES) != struct.pack("<3I", *records[i][1:]):
                    records.pop(i)
                    continue
                records.pop(i)
                sess.wpm(addr, zero)
                if sess.rpm(addr, MARKER_SLOT_BYTES) != zero:
                    raise LiveError("清除记号回读校验失败")
                cleared += 1
        return {"ok": True, "era": era, "cleared_count": cleared}


# --- Verified native single-point anti-duplicate grant ---

def _suspend_threads(k32: ctypes.WinDLL, pid: int) -> list[int]:
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
    if not snap or snap == ctypes.c_void_p(-1).value:
        raise LiveError("无法挂起目标进程线程")
    handles: list[int] = []
    try:
        te = THREADENTRY32()
        te.dwSize = ctypes.sizeof(THREADENTRY32)
        if not k32.Thread32First(snap, ctypes.byref(te)):
            raise LiveError("无法枚举游戏线程")
        while True:
            if te.th32OwnerProcessID == pid:
                th = k32.OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, False, te.th32ThreadID)
                if not th:
                    raise LiveError("无法打开游戏线程")
                try:
                    if k32.SuspendThread(th) == 0xFFFFFFFF:
                        raise LiveError("无法暂停游戏线程")
                except BaseException:
                    k32.CloseHandle(th)
                    raise
                handles.append(th)
            if not k32.Thread32Next(snap, ctypes.byref(te)):
                if ctypes.get_last_error() != 18 or not handles:  # ERROR_NO_MORE_FILES
                    raise LiveError("游戏线程枚举不完整")
                break
    except BaseException:
        _resume_threads(k32, handles)
        raise
    finally:
        k32.CloseHandle(snap)
    return handles


def _resume_threads(k32: ctypes.WinDLL, handles: list[int]) -> None:
    failed = False
    for th in handles:
        try:
            if k32.ResumeThread(th) in (0, 0xFFFFFFFF):
                failed = True
        except Exception:
            failed = True
        finally:
            try:
                if not k32.CloseHandle(th):
                    failed = True
            except Exception:
                failed = True
    if failed:
        _WRITE_FAULT.set()
        raise LiveError("游戏线程恢复异常，已停用写入。请重启游戏和助手。")


def _any_rip_in(k32: ctypes.WinDLL, handles: list[int], lo: int, hi: int) -> bool:
    storage = ctypes.create_string_buffer(ctypes.sizeof(_X64ContextMinimal) + 15)
    ctx = _X64ContextMinimal.from_address((ctypes.addressof(storage) + 15) & ~15)
    for th in handles:
        ctx.ContextFlags = CONTEXT_CONTROL
        if not k32.GetThreadContext(th, ctypes.byref(ctx)) or lo <= ctx.Rip < hi:
            return True
    return not handles


def _alloc_near(k32: ctypes.WinDLL, handle: int, anchor: int, size: int = 0x1000) -> int:
    step = 0x10000
    for delta in range(step, 0x60000000, step):
        for cand in (anchor - delta, anchor + delta):
            if cand < 0x10000000:
                continue
            addr = k32.VirtualAllocEx(handle, ctypes.c_void_p(cand), size, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE)
            if addr:
                rel = addr - (anchor + 5)
                if -0x7FFF0000 <= rel <= 0x7FFF0000:
                    return int(addr)
                k32.VirtualFreeEx(handle, ctypes.c_void_p(addr), 0, MEM_RELEASE)
    raise LiveError("无法在目标调用点附近分配跳板内存")


def _build_grant_trampoline(
    data_addr: int,
    fn_drain: int,
    fn_build: int,
    fn_add: int,
    fn_ormask: int,
    item_id: int,
    count: int,
    object_id: int,
    mask_bit: int,
) -> bytes:
    code = bytearray()
    code += b"\x53\x56\x57\x41\x54"
    code += b"\x48\x83\xEC\x58"
    code += b"\x49\xBC" + struct.pack("<Q", data_addr)
    code += b"\xF0\x41\xFF\x44\x24\x04"  # lock inc [r12+4]
    # Shadow space and fifth argument occupy 00..27. RCX is unchanged.
    save_xmm = b"\xF3\x0F\x7F\x44\x24\x30\xF3\x0F\x7F\x4C\x24\x40"
    load_xmm = b"\xF3\x0F\x6F\x44\x24\x30\xF3\x0F\x6F\x4C\x24\x40"
    code += save_xmm + load_xmm
    code += b"\x48\xB8" + struct.pack("<Q", fn_drain) + b"\xFF\xD0"
    code += b"\x31\xC0\xBA\x01\x00\x00\x00\xF0\x41\x0F\xB1\x14\x24\x0F\x85"
    jnz_done_pos = len(code)
    code += b"\x00\x00\x00\x00"
    code += b"\x49\x8D\x8C\x24\x00\x01\x00\x00"
    code += b"\xBA" + struct.pack("<I", item_id)
    code += b"\x41\xB8" + struct.pack("<I", count)
    code += b"\x48\xB8" + struct.pack("<Q", fn_build) + b"\xFF\xD0"
    code += b"\x49\x8B\x4C\x24\x10"
    code += b"\x49\x8D\x94\x24\x00\x02\x00\x00"
    code += b"\x4D\x8D\x84\x24\x00\x01\x00\x00"
    code += b"\x4D\x8D\x4C\x24\x20"
    code += b"\x48\xC7\x44\x24\x20\x00\x00\x00\x00"
    code += b"\x48\xB8" + struct.pack("<Q", fn_add) + b"\xFF\xD0"
    code += b"\x41\x0F\xB7\x84\x24\x04\x02\x00\x00\x85\xC0\x0F\x85"
    jnz_fail_pos = len(code)
    code += b"\x00\x00\x00\x00"
    code += b"\x49\x8B\x4C\x24\x08"
    code += b"\xBA" + struct.pack("<I", object_id)
    code += b"\x41\xB8" + struct.pack("<I", mask_bit)
    code += b"\x48\xB8" + struct.pack("<Q", fn_ormask) + b"\xFF\xD0"
    code += b"\x41\xC7\x04\x24\x02\x00\x00\x00\xE9"
    jmp_done_pos = len(code)
    code += b"\x00\x00\x00\x00"
    fail_off = len(code)
    code += b"\x41\xC7\x04\x24\x03\x00\x00\x00"
    done_off = len(code)
    code += load_xmm + b"\xF0\x41\xFF\x4C\x24\x04"  # lock dec [r12+4]
    code += b"\x48\x83\xC4\x58\x41\x5C\x5F\x5E\x5B\xC3"
    struct.pack_into("<i", code, jnz_done_pos, done_off - (jnz_done_pos + 4))
    struct.pack_into("<i", code, jnz_fail_pos, fail_off - (jnz_fail_pos + 4))
    struct.pack_into("<i", code, jmp_done_pos, done_off - (jmp_done_pos + 4))
    return bytes(code)


def grant_map_point_native(
    object_id: int, item_id: int, count: int, mask_bit: int
) -> dict[str, Any]:
    if mask_bit not in (0x100, 0x200, 0x400):
        raise ValueError("无效的防重掩码位，已拒绝执行")
    if item_id not in (0x834D, 0x7BD0, 0xD8FD, 0x6C68, 0x133D, 0x6CCE):
        raise ValueError("仅允许发放技能容量传书或手记，已拒绝执行")

    with _LIVE_WRITE_LOCK, _LiveSession(writable=True) as sess:
        # 1. Verify five function heads and the call target
        for name, expected in NATIVE_HEADS.items():
            raw = sess.rpm(sess.base + NATIVE_SITES[name], 16)
            if raw != bytes.fromhex(expected):
                raise LiveError("游戏代码指纹不匹配，已安全中止")
        call_site = sess.base + NATIVE_SITES["Call"]
        orig_5 = sess.rpm(call_site, 5)
        op, disp = struct.unpack("<Bi", orig_5)
        if op != 0xE8 or NATIVE_SITES["Call"] + 5 + disp != NATIVE_SITES["DrainPickupQueue"]:
            raise LiveError("调度点指令校验不匹配，已安全中止")

        # 2. Anti-duplicate guard on live object node
        states = sess.read_object_states({object_id: mask_bit})
        st = states.get(object_id)
        if st is None:
            raise LiveError("未在运行内存中定位到该地图点位，已安全中止")
        if st["picked"]:
            raise LiveError("该点位已经获取过，已阻止重复发放")

        wrapper = sess.ptr(sess.base + RVA_WORLD_WRAPPER)
        inventory = sess.ptr(sess.base + RVA_INVENTORY_ROOT)

        k32 = sess.k32
        if object_id in _BLOCKED_GRANT_OIDS:
            raise LiveError("此点位上次获取结果不确定，已禁止重复获取。")
        before_qty = sess.read_quantity(item_id)
        patched = False
        attempted = False
        state = 0
        site = ctypes.c_void_p(call_site)

        def _write_call(value: bytes) -> None:
            sess.wpm(call_site, value)
            if not k32.FlushInstructionCache(sess.handle, site, 5) or sess.rpm(call_site, 5) != value:
                raise LiveError("游戏指令校验失败")

        def _swap(value: bytes) -> None:
            nonlocal patched, attempted
            threads = _suspend_threads(k32, sess.pid)
            safe_to_resume = True
            try:
                old = wt.DWORD()
                if not patched and sess.rpm(call_site, 5) != orig_5:
                    raise LiveError("游戏调度点已变化，已中止")
                if not k32.VirtualProtectEx(sess.handle, site, 5, PAGE_EXECUTE_READWRITE, ctypes.byref(old)):
                    raise LiveError("无法修改游戏代码页保护")
                try:
                    if not patched:
                        attempted = True
                        try:
                            _write_call(value)
                            patched = True
                        except BaseException:
                            # Repair even a short write before resuming any thread.
                            repaired = False
                            for _ in range(3):
                                try:
                                    _write_call(orig_5)
                                    repaired = True
                                    break
                                except BaseException:
                                    continue
                            if not repaired:
                                _WRITE_FAULT.set()
                                safe_to_resume = False
                            raise
                    else:
                        restored = False
                        last_exc: BaseException | None = None
                        for _ in range(3):
                            try:
                                _write_call(value)
                                restored = True
                                break
                            except BaseException as exc:
                                last_exc = exc
                        if not restored:
                            _WRITE_FAULT.set()
                            safe_to_resume = False
                            raise last_exc or LiveError("游戏代码恢复失败，已停用写入")
                        patched = False
                finally:
                    if not k32.VirtualProtectEx(sess.handle, site, 5, old.value, ctypes.byref(wt.DWORD())):
                        _WRITE_FAULT.set()
                        raise LiveError("游戏代码页保护恢复失败，已停用写入")
            finally:
                if safe_to_resume:
                    _resume_threads(k32, threads)
                else:
                    for h in threads:
                        k32.CloseHandle(h)

        page = _alloc_near(k32, sess.handle, call_site, 0x1000)
        try:
            data_addr = page + 0x400
            tramp = _build_grant_trampoline(
                data_addr,
                sess.base + NATIVE_SITES["DrainPickupQueue"],
                sess.base + NATIVE_SITES["BuildItem"],
                sess.base + NATIVE_SITES["AddItem"],
                sess.base + NATIVE_SITES["OrMaskA"],
                item_id,
                count,
                object_id,
                mask_bit,
            )
            init_data = bytearray(0x400)
            struct.pack_into("<I", init_data, 0x00, 0)
            struct.pack_into("<Q", init_data, 0x08, wrapper)
            struct.pack_into("<Q", init_data, 0x10, inventory)
            struct.pack_into("<i", init_data, 0x20, -1)
            sess.wpm(page, tramp)
            sess.wpm(data_addr, bytes(init_data))
            if not k32.FlushInstructionCache(sess.handle, ctypes.c_void_p(page), 0x1000):
                raise LiveError("无法准备游戏调用")
            patch_5 = struct.pack("<Bi", 0xE8, page - (call_site + 5))
            _BLOCKED_GRANT_OIDS.add(object_id)
            try:
                _swap(patch_5)
                deadline = time.monotonic() + 3.0
                while time.monotonic() < deadline:
                    state = struct.unpack("<I", sess.rpm(data_addr, 4))[0]
                    if state in (2, 3):
                        break
                    time.sleep(0.02)
            finally:
                if patched:
                    try:
                        _swap(orig_5)
                    except BaseException:
                        _WRITE_FAULT.set()
                        raise LiveError("游戏代码恢复失败，已停用写入。请重启游戏和助手。")
            # Only reached after successful installation, polling and restoration.
            if state in (2, 3):
                threads = _suspend_threads(k32, sess.pid)
                try:
                    current, in_flight = struct.unpack("<II", sess.rpm(data_addr, 8))
                    if (current == state and in_flight == 0
                            and not _any_rip_in(k32, threads, page, page + 0x1000)):
                        k32.VirtualFreeEx(sess.handle, ctypes.c_void_p(page), 0, MEM_RELEASE)
                finally:
                    _resume_threads(k32, threads)
        finally:
            if not attempted:
                _BLOCKED_GRANT_OIDS.discard(object_id)
                k32.VirtualFreeEx(sess.handle, ctypes.c_void_p(page), 0, MEM_RELEASE)

        after_qty = sess.read_quantity(item_id)
        after = sess.read_object_states({object_id: mask_bit}).get(object_id, {})
        if after_qty > before_qty and not after.get("mask_set"):
            raise LiveError("道具已入包，但点位未确认。已禁止重复获取，请在游戏中核对。")
        if state == 3 and after_qty == before_qty and after.get("mask_set") is False:
            _BLOCKED_GRANT_OIDS.discard(object_id)
            raise LiveError("背包空间不足或已达持有上限，未发放道具")
        if state != 2 or not after.get("mask_set") or after_qty <= before_qty:
            raise LiveError("无法确认获取结果，已禁止重复获取，请在游戏中核对。")
        _BLOCKED_GRANT_OIDS.discard(object_id)
        return {
            "ok": True,
            "object_id": object_id,
            "item_id": item_id,
            "count": count,
        }
