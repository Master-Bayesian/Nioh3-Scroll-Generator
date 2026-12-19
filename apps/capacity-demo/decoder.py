"""Read-only Nioh 3 skill capacity save analyzer (standalone demo).

Strict read-only guarantees:
- Never modifies any save file, backup file, or game memory.
- Decrypts save containers via the local read-only Rust decryptor (`bin/save_decrypt.exe`)
  using either the source path directly or an isolated temporary copy for uploaded bytes.
- Locates all save blocks dynamically by top-level TLV tags (compatible with 2.0.0.2 and 3.0.2.0).
"""

from __future__ import annotations

import hashlib
import json
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

DEMO_ROOT = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent))
CATALOG_PATH = DEMO_ROOT / "data" / "catalog_v302.json"
DECRYPTOR_PATH = DEMO_ROOT / "bin" / "save_decrypt.exe"

USER_SAVE_BYTES = 0x90_01B0
USER_SAVE_MAGIC = b"RNNUSR"
TLV_START_OFFSET = 0x190

TAG_CAPACITY = 0x6EEA1A44
TAG_CAPACITY_BASE = 0x4404FE9A
TAG_CAPACITY_ADDED = 0x68BAC844
TAG_BAG = 0xE255E585
TAG_EXPLORATION = 0x42FF28A9
TAG_SHOP = 0xFAC3C42A
TAG_MAP_OBJECTS = 0x1A7130B5
TAG_COLLECT_FLAGS = 0xB4801375
TAG_MISSIONS = 0x5E2C51C8
TAG_ENEMY_A = 0xA0643F92
TAG_ENEMY_B = 0x22B2E7BC
TAG_MARKERS = 0xE5C70128

ITEM_ORDER = [
    ("0x834d", "common", "scroll", "武人传书"),
    ("0x7bd0", "samurai", "scroll", "武士传书"),
    ("0xd8fd", "ninja", "scroll", "忍者传书"),
    ("0x6c68", "common", "note", "武人手记"),
    ("0x133d", "samurai", "note", "武士手记"),
    ("0x6cce", "ninja", "note", "忍者手记"),
]

CATEGORY_LABELS = {
    "common": "共通",
    "samurai": "武士",
    "ninja": "忍者",
}

MARKER_GROUP_ERA_HINTS = {
    0x96: "战国",
    0xB1: "平安",
    0xE0: "幕末",
    0x35: "江户",
    0xEA: "岛原 (DLC2)",
    0xC0: "久远之隙",
}

MARKER_ICON_IDS = {
    4756: "白·鬼头", 21655: "白·星星★", 17993: "白·感叹号!", 7231: "白·问号?", 40480: "白·包裹",
    15415: "黄·鬼头", 20367: "黄·星星★", 756: "黄·感叹号!", 33139: "黄·问号?", 25196: "黄·包裹",
    53282: "蓝·鬼头", 22988: "蓝·星星★", 51997: "蓝·感叹号!", 38090: "蓝·问号?", 31364: "蓝·包裹",
    16519: "紫·鬼头", 35187: "紫·星星★", 50798: "紫·感叹号!", 4353: "紫·问号?", 6617: "紫·包裹",
}


def load_catalog() -> dict[str, Any]:
    return json.loads(CATALOG_PATH.read_text(encoding="utf-8"))


def decrypt_save_file(path: Path) -> bytes:
    if not DECRYPTOR_PATH.is_file():
        raise FileNotFoundError(f"Decryptor binary not found: {DECRYPTOR_PATH}")
    if not path.is_file():
        raise FileNotFoundError(f"Save file not found: {path}")
    proc = subprocess.run(
        [str(DECRYPTOR_PATH), str(path)],
        capture_output=True,
        check=False,
        timeout=15,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    if proc.returncode != 0:
        err = proc.stderr.decode("utf-8", errors="replace").strip()
        raise RuntimeError(f"Failed to decrypt save: {err or f'exit {proc.returncode}'}")
    data = proc.stdout
    if len(data) != USER_SAVE_BYTES or data[:6] != USER_SAVE_MAGIC:
        raise ValueError(
            f"Invalid decrypted user save (len={len(data)}, magic={data[:6]!r})"
        )
    return data


def decrypt_save_bytes(raw: bytes) -> bytes:
    with tempfile.NamedTemporaryFile(prefix="nioh3_ro_", suffix=".bin", delete=False) as tf:
        tf.write(raw)
        tmp_path = Path(tf.name)
    try:
        return decrypt_save_file(tmp_path)
    finally:
        try:
            tmp_path.unlink(missing_ok=True)
        except OSError:
            pass


def parse_top_level_tlv(blob: bytes) -> dict[int, tuple[int, bytes]]:
    """Return mapping of tag -> (block_offset, payload_bytes)."""
    blocks: dict[int, tuple[int, bytes]] = {}
    i = TLV_START_OFFSET
    total = len(blob)
    while i + 8 <= total:
        tag, length = struct.unpack_from("<II", blob, i)
        if tag == 0 or i + 8 + length > total:
            break
        blocks[tag] = (i, blob[i + 8 : i + 8 + length])
        i += 8 + length
    return blocks


def _u32(buf: bytes, off: int) -> int:
    return struct.unpack_from("<I", buf, off)[0]


def _u16(buf: bytes, off: int) -> int:
    return struct.unpack_from("<H", buf, off)[0]


def _parse_capacity(payload: bytes) -> list[dict[str, Any]]:
    if len(payload) < 4 + 3 * 24:
        raise ValueError(f"Unexpected capacity payload length: {len(payload)}")
    count = _u32(payload, 0)
    if count != 3:
        raise ValueError(f"Expected 3 capacity rows, got {count}")
    keys = ["common", "samurai", "ninja"]
    rows = []
    for idx, cat in enumerate(keys):
        off = 4 + idx * 24
        k1, l1, base_val, k2, l2, added_val = struct.unpack_from("<6I", payload, off)
        if (k1, l1, k2, l2) != (TAG_CAPACITY_BASE, 4, TAG_CAPACITY_ADDED, 4):
            raise ValueError(f"Unexpected inner capacity tags at row {idx}")
        rows.append(
            {
                "category": cat,
                "label": CATEGORY_LABELS[cat],
                "base": base_val,
                "added": added_val,
                "total": base_val + added_val,
                "standard_base": base_val == 10,
            }
        )
    return rows


def _parse_bag_counts(payload: bytes) -> dict[str, int]:
    """Extract held (unsettled) counts for the 6 capacity items from tag 0xE255E585."""
    data = payload[4:]
    counts: dict[str, int] = {hex_id: 0 for hex_id, *_ in ITEM_ORDER}
    target_ids = {int(hex_id, 16): hex_id for hex_id, *_ in ITEM_ORDER}
    stride = 232
    for off in range(0, len(data) - stride + 1, stride):
        id1, id2 = struct.unpack_from("<HH", data, off)
        if id1 == id2 and id1 in target_ids:
            counts[target_ids[id1]] = _u32(data, off + 4)
    return counts


def _parse_table(payload: bytes, stride: int, key_u32: bool = False) -> dict[int, bytes]:
    data = payload[4:]
    out: dict[int, bytes] = {}
    for off in range(0, len(data) - stride + 1, stride):
        rec = data[off : off + stride]
        key = _u32(rec, 8) if key_u32 else _u16(rec, 8)
        if key != 0:
            out[key] = rec
    return out


def _parse_markers(payload: bytes) -> list[dict[str, Any]]:
    """Decode in-game custom map MARKER records from tag 0xE5C70128 (12 groups x 50 slots)."""
    if len(payload) < 4:
        return []
    group_count = _u32(payload, 0)
    markers: list[dict[str, Any]] = []
    group_stride = 1821
    record_stride = 36
    for g in range(min(group_count, 12)):
        g_off = 4 + g * group_stride
        if g_off + group_stride > len(payload):
            break
        group_value = payload[g_off + 8]
        slot_count = _u32(payload, g_off + 17)
        for s in range(min(slot_count, 50)):
            r_off = g_off + 21 + s * record_stride
            if r_off + record_stride > len(payload):
                break
            f1 = _u32(payload, r_off + 8)
            x_val = _u32(payload, r_off + 20)
            z_val = _u32(payload, r_off + 32)
            if f1 == 0 and x_val == 0 and z_val == 0:
                continue
            icon_label = MARKER_ICON_IDS.get(f1, "未知图标")
            markers.append(
                {
                    "group_index": g,
                    "group_value": group_value,
                    "group_value_hex": f"0x{group_value:02x}",
                    "era_hint": MARKER_GROUP_ERA_HINTS.get(group_value, f"分组 {g} (0x{group_value:02x})"),
                    "slot_index": s,
                    "field1": f1,
                    "icon_candidate": icon_label,
                    "x": x_val,
                    "z": z_val,
                }
            )
    return markers


def analyze_decrypted_save(
    blob: bytes,
    *,
    source_name: str = "SAVEDATA.BIN",
    file_sha256: str | None = None,
    catalog: dict[str, Any] | None = None,
) -> dict[str, Any]:
    if catalog is None:
        catalog = load_catalog()

    blocks = parse_top_level_tlv(blob)
    if TAG_CAPACITY not in blocks:
        raise ValueError("Capacity TLV block (0x6EEA1A44) not found in save")

    cap_off, cap_payload = blocks[TAG_CAPACITY]
    capacity_rows = _parse_capacity(cap_payload)

    bag_counts = _parse_bag_counts(blocks[TAG_BAG][1]) if TAG_BAG in blocks else {}
    reg_table = _parse_table(blocks[TAG_EXPLORATION][1], 46) if TAG_EXPLORATION in blocks else {}
    shop_table = _parse_table(blocks[TAG_SHOP][1], 38) if TAG_SHOP in blocks else {}
    obj_table = (
        _parse_table(blocks[TAG_MAP_OBJECTS][1], 173, key_u32=True)
        if TAG_MAP_OBJECTS in blocks
        else {}
    )
    flag_table = _parse_table(blocks[TAG_COLLECT_FLAGS][1], 64) if TAG_COLLECT_FLAGS in blocks else {}
    mission_table = _parse_table(blocks[TAG_MISSIONS][1], 385) if TAG_MISSIONS in blocks else {}
    enemy_a_table = (
        _parse_table(blocks[TAG_ENEMY_A][1], 32, key_u32=True) if TAG_ENEMY_A in blocks else {}
    )
    enemy_b_table = (
        _parse_table(blocks[TAG_ENEMY_B][1], 32, key_u32=True) if TAG_ENEMY_B in blocks else {}
    )
    markers = _parse_markers(blocks[TAG_MARKERS][1]) if TAG_MARKERS in blocks else []

    # 1. Exploration regions (42 regions)
    regions_result = []
    expl_claimed_notes = {"common": 0, "samurai": 0, "ninja": 0}
    expl_missing_notes = {"common": 0, "samurai": 0, "ninja": 0}
    expl_claimed_scrolls = {"common": 0, "samurai": 0, "ninja": 0}
    expl_missing_scrolls = {"common": 0, "samurai": 0, "ninja": 0}

    for r in catalog["regions"]:
        rkey = r["region_key"]
        rec = reg_table.get(rkey)
        score = _u32(rec, 20) if rec else 0
        tier_claimed = _u16(rec, 44) if rec else 0
        exploration_level = sum(1 for t in r["thresholds"] if score >= t)
        effective_tier = max(tier_claimed, exploration_level)
        rewards_out = []
        missing_count = 0
        for rw in r["rewards"]:
            claimed = effective_tier >= rw["tier"]
            cnt = rw.get("count", 1)
            cat = rw["category"]
            if rw["item_type"] == "note":
                if claimed:
                    expl_claimed_notes[cat] += cnt
                else:
                    expl_missing_notes[cat] += cnt
                    missing_count += cnt
            else:
                if claimed:
                    expl_claimed_scrolls[cat] += cnt
                else:
                    expl_missing_scrolls[cat] += cnt
                    missing_count += cnt
            rewards_out.append({**rw, "claimed": claimed})

        regions_result.append(
            {
                "region_id": r["region_id"],
                "region_key": rkey,
                "name": r["name"],
                "era": r["era"],
                "score": score,
                "tier_claimed": tier_claimed,
                "exploration_level": exploration_level,
                "max_tier": 4,
                "thresholds": r["thresholds"],
                "rewards": rewards_out,
                "missing_count": missing_count,
                "has_capacity_rewards": len(rewards_out) > 0,
            }
        )

    # 2. Shops (45 entries)
    shops_result = []
    shop_bought_scrolls = {"common": 0, "samurai": 0, "ninja": 0}
    shop_bought_notes = {"common": 0, "samurai": 0, "ninja": 0}
    for s in catalog["shops"]:
        skey = s["shop_key"]
        rec = shop_table.get(skey)
        bought = _u32(rec, 18) if rec else 0
        limit_c = s.get("limit_candidate") or 0
        cat = s["category"]
        if s["item_type"] == "scroll":
            shop_bought_scrolls[cat] += bought
        else:
            shop_bought_notes[cat] += bought
        shops_result.append(
            {
                **s,
                "bought": bought,
                "status": "bought" if bought > 0 else "unbought",
                "remaining_candidate": max(0, limit_c - bought) if limit_c else None,
            }
        )

    # 3. Map points (catalog entries with 3D coordinates, merged across NG1/NG2/NG3 +0x25..+0x27)
    map_points_result = []
    map_picked_scrolls = {"common": 0, "samurai": 0, "ninja": 0}
    map_picked_notes = {"common": 0, "samurai": 0, "ninja": 0}
    seen_map_objs: set[int] = set()

    for pt in catalog["map_points"]:
        oid = pt["object_id"]
        skey = pt["save_key"]
        orec = obj_table.get(oid)
        ng_states = [orec[37], orec[38], orec[39], orec[40]] if orec else [None, None, None, None]
        obj_state = orec[39] if orec else None
        flag_present = (skey in flag_table) if skey else None
        mask_bit = int(pt.get("mask_bit", 0))
        mask_set = bool(orec and mask_bit and (_u32(orec, 20) & mask_bit))
        opened = bool(orec and (any(orec[37:41]) or mask_set))
        strict_confirmed = bool(opened and flag_present)
        cat = pt["category"]
        cnt = pt.get("count", 1)
        if cat in map_picked_scrolls and opened and oid not in seen_map_objs:
            seen_map_objs.add(oid)
            if pt["item_type"] == "scroll":
                map_picked_scrolls[cat] += cnt
            else:
                map_picked_notes[cat] += cnt
        map_points_result.append(
            {
                **pt,
                "ng_states": ng_states,
                "object_state": obj_state,
                "flag_present": flag_present,
                "opened": opened,
                "strict_confirmed": strict_confirmed,
            }
        )

    # 3b. Missions (37 missions with capacity first-clear rewards)
    missions_result = []
    mission_scrolls = {"common": 0, "samurai": 0, "ninja": 0}
    mission_notes = {"common": 0, "samurai": 0, "ninja": 0}
    for m in catalog.get("missions", []):
        mrec = mission_table.get(m["mission_key"])
        slots_out = []
        missing_in_mission = 0
        for sl in m["slots"]:
            j = sl["slot"]
            cleared = bool(mrec and mrec[70 + j] > 0)
            for it in sl["items"]:
                cat = it["category"]
                if cleared:
                    if it["item_type"] == "scroll":
                        mission_scrolls[cat] += it["count"]
                    else:
                        mission_notes[cat] += it["count"]
                else:
                    missing_in_mission += it["count"]
            slots_out.append({**sl, "cleared": cleared, "untested_slot": False})
        missions_result.append(
            {
                **m,
                "slots": slots_out,
                "missing_count_ng1_3": missing_in_mission,
            }
        )

    # 3c. Enemy capacity drops (3 Shimabara candidate bosses/elites)
    enemies_result = []
    enemy_scrolls = {"common": 0, "samurai": 0, "ninja": 0}
    enemy_notes = {"common": 0, "samurai": 0, "ninja": 0}
    for e in catalog.get("enemies", []):
        eid = e["enemy_id"]
        ra = enemy_a_table.get(eid)
        rb = enemy_b_table.get(eid)
        defeated = bool(ra and rb and any(ra[24:32]) and any(rb[24:32]))
        for it in e["items"]:
            cat = it["category"]
            if defeated:
                if it["item_type"] == "scroll":
                    enemy_scrolls[cat] += it["count"]
                else:
                    enemy_notes[cat] += it["count"]
        enemies_result.append({**e, "defeated": defeated})

    # 4. Unsettled note remainders & scrolls in bag
    bag_summary = {
        "common": {
            "scrolls_held": bag_counts.get("0x834d", 0),
            "notes_held": bag_counts.get("0x6c68", 0),
        },
        "samurai": {
            "scrolls_held": bag_counts.get("0x7bd0", 0),
            "notes_held": bag_counts.get("0x133d", 0),
        },
        "ninja": {
            "scrolls_held": bag_counts.get("0xd8fd", 0),
            "notes_held": bag_counts.get("0x6cce", 0),
        },
    }

    # 5. Accounting breakdown per category (merged NG1-3 map + shop + exploration + missions + enemy candidates)
    accounting = []
    for row in capacity_rows:
        cat = row["category"]
        rem = bag_summary[cat]["notes_held"]
        total_scrolls = (
            shop_bought_scrolls[cat]
            + expl_claimed_scrolls[cat]
            + map_picked_scrolls[cat]
            + mission_scrolls[cat]
            + enemy_scrolls[cat]
        )
        total_notes = (
            shop_bought_notes[cat]
            + expl_claimed_notes[cat]
            + map_picked_notes[cat]
            + mission_notes[cat]
            + enemy_notes[cat]
        )
        # Note-equivalent gap (4 notes = 1 capacity point), accounting for unsettled bag remainder
        actual_note_units = (row["total"] - row["base"]) * 4 + rem
        explained_note_units = total_scrolls * 4 + total_notes
        gap_notes = actual_note_units - explained_note_units
        explained_equiv = row["base"] + (explained_note_units - rem) / 4.0

        accounting.append(
            {
                "category": cat,
                "label": row["label"],
                "base": row["base"],
                "added": row["added"],
                "total": row["total"],
                "standard_base": row["standard_base"],
                "notes_held": rem,
                "scrolls_held": bag_summary[cat]["scrolls_held"],
                "shop_scrolls": shop_bought_scrolls[cat],
                "shop_notes": shop_bought_notes[cat],
                "exploration_scrolls": expl_claimed_scrolls[cat],
                "exploration_notes": expl_claimed_notes[cat],
                "exploration_missing_notes": expl_missing_notes[cat],
                "map_opened_scrolls": map_picked_scrolls[cat],
                "map_opened_notes": map_picked_notes[cat],
                "mission_scrolls": mission_scrolls[cat],
                "mission_notes": mission_notes[cat],
                "enemy_scrolls": enemy_scrolls[cat],
                "enemy_notes": enemy_notes[cat],
                "explained_equivalent": round(explained_equiv, 2),
                "gap_notes": gap_notes,
            }
        )

    return {
        "meta": {
            "source_name": source_name,
            "file_sha256": file_sha256,
            "decrypted_size": len(blob),
            "top_level_block_count": len(blocks),
            "capacity_tag_offset": f"0x{cap_off:x}",
            "schema_version": catalog["schema_version"],
            "catalog_game_version": catalog["game_version"],
            "read_only": True,
            "notes": [
                "纯只读分析：不会修改任何存档或游戏内存。",
                "已整合跨三周目地图拾取(+0x25..+0x27)、任务首通(0x5E2C51C8)、商店(0xFAC3C42A)、42区域探索(0x42FF28A9)及岛原传书敌人候选。",
            ],
        },
        "summary": accounting,
        "regions": regions_result,
        "shops": shops_result,
        "map_points": map_points_result,
        "missions": missions_result,
        "enemies": enemies_result,
        "markers": markers,
    }


def analyze_save_path(path: Path, catalog: dict[str, Any] | None = None) -> dict[str, Any]:
    with path.open("rb") as stream:
        raw = stream.read(USER_SAVE_BYTES + 1)
    if len(raw) != USER_SAVE_BYTES:
        raise ValueError("存档大小不正确")
    sha = hashlib.sha256(raw).hexdigest()
    blob = decrypt_save_bytes(raw)
    return analyze_decrypted_save(
        blob,
        source_name=str(path),
        file_sha256=sha,
        catalog=catalog,
    )


def discover_local_saves() -> list[dict[str, str]]:
    """Discover local Nioh 3 SAVEDATA.BIN files (read-only)."""
    found: list[dict[str, str]] = []
    local_app = os.environ.get("LOCALAPPDATA")
    if local_app:
        root = Path(local_app) / "KoeiTecmo" / "NIOH3" / "Savedata"
        if root.is_dir():
            for p in sorted(root.rglob("SAVEDATA.BIN")):
                if "SYSTEMSAVEDATA" in str(p).upper():
                    continue
                found.append(
                    {
                        "label": f"本机存档 · {p.parent.parent.name}/{p.parent.name}",
                        "path": str(p),
                    }
                )
    return found


if __name__ == "__main__":
    import sys

    if len(sys.argv) < 2:
        saves = discover_local_saves()
        if not saves:
            print("Usage: python decoder.py <path-to-SAVEDATA.BIN>")
            raise SystemExit(1)
        target = Path(saves[0]["path"])
    else:
        target = Path(sys.argv[1])
    res = analyze_save_path(target)
    print(json.dumps(res["summary"], ensure_ascii=False, indent=2))
