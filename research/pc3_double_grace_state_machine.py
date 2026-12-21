"""Offline exhaustive state-machine verifier for PC 2.02 and PC 3.0.2.0 Grace lifecycles.

Solidifies the bounded BFS model developed during the DLC2 double-Grace forensic audit
(`docs/knowledge/versions/pc-v3.00.02/double-grace-and-lifecycle-audit.md`).

Uses Python's standard library only with zero external or host-path dependencies.

Key native RVA anchors modeled:
- Equipment (Machine A):
  - Grace append guard: PC 3.0.2.0 `0x202846` (7-slot `+0x0E & 0x02` scan)
    vs PC 2.02 `0x5581A5` (target slot emptiness check only).
  - Shura: `ManualDefile` (`0x1EE44A0`, bits 10+30), `RandomDefile` (`0x2505AA8`,
    bit 10 only), `ConstructDefiled` (`0x34762C`, bit 10 only), `ShuraPurify`
    (`0x1EE400C`, Set+ bit 19, append `0x1EE4195`, reroll `0x2506DB4`),
    `ShuraAbortCleanup` (`0x1EE43EC`).
  - Stone of Penance escrow: `0x241FA60`/`0x241F65C`, serializers
    `0x240FCAC`/`0x240FEB0`, readers `0x23F9800`/`0x23F99E0` (`D'=D, E'=E&0x6F`).
  - Conditional probes: lossy unpack `0x24764CC`, unsynced offer `0x2354878`,
    and editor patch (`patch_equipment` / `gear_patch`).
  - Migrations: `MigrationB` (`0x11481A0`), `LegacyID` (`0x1147A10`).
- Scrolls (Machine B):
  - Load normalizer: `0x23E9E64` -> `0x250000C` (mode `0x12` skips `0x516D516D`;
    `0x58129C(9) == false` clamps R5 -> R4 without removing slots).
  - `MigrationA`: `0x1148120` (one-shot R4 `ID 1` -> Grace).
  - `Eye` (Finishing Touches): `0x236F0D8` -> `0x250062C` (R5 empty-pool writeback
    bug for `1E82`/`516D`, `rev1` R5 -> R4 downgrade clamp).
  - `Add_Revision`: `0x236F064` -> `0x2500430` (capacity R3=4, R4=6, R5=7).
  - `Merge` (Scroll Transference): `0x236F2F4` -> `0x25013A4` (`old==3` guard at
    `0x25014B7`, skipping `ID 1` replacement on R4 -> R5; fault branch `0x25014ED`).
  - Conditional probes: lossy unpack `0x247671C`, sparse hole before Grace
    entering `0x25067FC`, and anomalous preexisting R3 Grace.
"""

from __future__ import annotations

import argparse
from collections import Counter, deque
import json
from pathlib import Path
from typing import Any, Iterator

# Encoded slot alphabet: (effect_role, D_lock_bits, E_role_bits).
# Lowercase Grace letters represent Graces missing the `+0x0E & 0x02` role bit.
SLOTS: dict[str, tuple[str, int, int]] = {
    "_": ("Empty", 0, 0),
    "I": ("Innate", 64, 0),
    "F": ("FixedSet", 64, 1),
    "O": ("Ordinary", 0, 0),
    "S": ("Star", 0, 4),
    "A": ("GraceA", 0, 2),
    "B": ("GraceB", 0, 2),
    "a": ("GraceA", 0, 0),
    "b": ("GraceB", 0, 0),
    "X": ("Ordinary", 0, 2),
    "1": ("ID1", 0, 0),
}

_SLOT_ORDER = "IFOSXABab1"
SCROLL_CAPACITY: dict[int, int] = {3: 4, 4: 6, 5: 7}

# Expected fixpoint metrics locked from the PC 3.0.2.0 / 2.02 Step 2 audit.
EXPECTED_PROFILES: dict[str, dict[str, Any]] = {
    "A 302 base": {"states": 19998, "transitions": 91338, "max_depth": 7, "hits": set()},
    "A 202 base": {"states": 21276, "transitions": 95866, "max_depth": 8, "hits": set()},
    "A 302 fault": {"states": 24420, "transitions": 110864, "max_depth": 19, "hits": {"302 DOUBLE"}},
    "A 302 probe": {
        "states": 71434,
        "transitions": 358002,
        "max_depth": 9,
        "hits": {"302 UNMARKED", "302 DOUBLE"},
    },
    "A 202 probe": {
        "states": 70372,
        "transitions": 352634,
        "max_depth": 10,
        "hits": {"302 UNMARKED", "302 DOUBLE"},
    },
    "A 202 cycle4": {
        "states": 25272,
        "transitions": 115794,
        "max_depth": 20,
        "hits": {"202 DOUBLE", "302 DOUBLE"},
    },
    "B 302 base": {
        "states": 5814,
        "transitions": 35182,
        "max_depth": 9,
        "hits": {"302 STUCK", "302 DOWN", "302 OVER"},
    },
    "B 202 base": {
        "states": 2480,
        "transitions": 14704,
        "max_depth": 10,
        "hits": {"302 STUCK", "302 DOWN", "302 OVER"},
    },
    "B 302 fault": {
        "states": 6870,
        "transitions": 40590,
        "max_depth": 9,
        "hits": {"302 STUCK", "302 BOTH", "302 DOUBLE", "302 DOWN", "302 OVER"},
    },
    "B 302 probe": {
        "states": 20256,
        "transitions": 126838,
        "max_depth": 10,
        "hits": {"302 STUCK", "302 UNMARKED", "302 BOTH", "302 DOWN", "302 DOUBLE", "302 OVER"},
    },
    "B 202 probe": {
        "states": 7704,
        "transitions": 48644,
        "max_depth": 11,
        "hits": {"302 STUCK", "302 UNMARKED", "302 BOTH", "302 DOWN", "302 DOUBLE", "302 OVER"},
    },
}

_REFLAG_TABLE = str.maketrans("ab", "AB")
_LOSSY_TABLE = str.maketrans("ABX", "abO")

EquipmentState = tuple[int, str, int, str, int, int, str, tuple[int, str, int] | None]
ScrollState = tuple[int, str, int, int, int, int, str]


def pack(encoded: str) -> str:
    """Canonicalize occupied slots into a 7-character representative."""
    return "".join(sorted(encoded.replace("_", ""), key=_SLOT_ORDER.index)).ljust(7, "_")


def swap(encoded: str, index: int, value: str) -> str:
    return encoded[:index] + value + encoded[index + 1 :]


def reflag(encoded: str) -> str:
    """Model `0x25073E4` / `MigrationB` restoring the `+0x0E & 0x02` Grace role bit."""
    return encoded.translate(_REFLAG_TABLE)


def lossy(encoded: str) -> str:
    """Model lossy packed reconstruction (`0x24764CC` / `0x247671C`) dropping role bits."""
    return encoded.translate(_LOSSY_TABLE)


def grace_count(encoded: str) -> int:
    return sum(ch in "ABab" for ch in encoded)


def insert_grace(encoded: str, guard_seven_slots: bool) -> str:
    """Model Grace append with (`0x202846`) or without (`0x5581A5`) the 7-slot guard."""
    if "_" not in encoded or (guard_seven_slots and any(ch in "ABX" for ch in encoded)):
        return encoded
    return pack(encoded.replace("_", "B" if "A" in encoded.upper() else "A", 1))


def escrow_codec(encoded: str) -> str:
    """Assert Penance escrow roundtrip (`D'=D, E'=E&0x6F`) preserves every tracked bit."""
    assert all(SLOTS[ch][2] & 0x6F == SLOTS[ch][2] for ch in encoded)
    return encoded


def normalize_scroll_record(
    key: int,
    mode: int | None,
    grade: int,
    grade_31: int,
    gate: bool,
    level: int,
    lo: int,
    hi: int,
    x: int,
    y: int,
    item_class: int,
) -> tuple[int, int, int, int, int, int]:
    """Model PC 3.0.2.0 `0x250000C` (called from `0x23E9E64` when `0x58129C(9)` is false).

    - When `gate` (DLC2 / R5 entitlement `0x58129C(9)`) is true or `key == 0`, returns unchanged.
    - When `mode != 0x12` (18), rewrites `key` to `0x516D516D`; valid scrolls (`mode == 0x12`) keep `key`.
    - Clamps signed `grade` (`+0x30`) to `[3, 4]` and `grade_31` (`+0x31`) down to `<= 4` without deleting slots.
    - Bounds `level` to `[1, 200]` and `[x, y]` (`+0x10`, `+0x12`) to `[lo, hi]` (`0x0B22` for class 5).
    """
    if gate or not key:
        return key, grade, grade_31, level, x, y
    if mode is not None and mode != 18:
        key = 0x516D516D
    if item_class == 5:
        lo = hi = 0x0B22
    signed = lambda val: val - 256 if val > 127 else val
    return (
        key,
        max(3, min(signed(grade), 4)),
        4 if signed(grade_31) > 4 else grade_31,
        max(1, min(200, level)),
        max(lo, min(x, hi)),
        max(lo, min(y, hi)),
    )


def seeds_equipment(version: int) -> Iterator[tuple[str, EquipmentState]]:
    """Generate initial Machine A (equipment) states for PC `202` or `302`."""
    for base_kind in ("weapon", "armor", "accessory"):
        for fixed in (False, True):
            kind = base_kind + ("_fixedset" if fixed else "_plain")
            for grade in range(6 if version == 302 else 5):
                for src in ("FreshDrop", "Forge", "AuthoredReward"):
                    if src == "Forge" and grade > 3:
                        continue
                    roles = ("F",) if fixed else (("", "A") if grade >= 4 else ("",))
                    for role in roles:
                        for n_ord in range(7):
                            for star in (0, 1):
                                if 1 + n_ord + star + len(role) <= 7:
                                    core = "I" + "O" * n_ord + "S" * star
                                    for flag in (0, 4):
                                        yield (
                                            f"{src} {kind} R{grade}",
                                            (version, kind, grade, "Bag", flag, 0, pack(core + role), None),
                                        )


def equipment_transitions(
    state: EquipmentState,
    probe: bool,
    fault: bool,
    allow_pc202_cycle4: bool,
) -> Iterator[tuple[str, EquipmentState]]:
    """Enumerate outgoing Machine A (equipment) transitions."""
    v, kind, grade, loc, flags, migration, encoded, escrow_orig = state
    is_accessory = kind.startswith("accessory")
    is_fixed = kind.endswith("fixedset")

    def mk(
        r: int = grade,
        c: str = loc,
        h: int = flags,
        z: str = encoded,
        orig: tuple[int, str, int] | None = escrow_orig,
    ) -> EquipmentState:
        return (v, kind, r, c, h, migration, z, orig)

    if v == 202:
        yield "Upgrade_202_to_302", (302, kind, grade, loc, flags, 0, encoded, escrow_orig)
    if v == 302 and migration < 2:
        next_slots = reflag(encoded) if migration == 0 and (flags & 4) and not escrow_orig else encoded
        yield ("MigrationB", "LegacyID")[migration], (v, kind, grade, loc, flags, migration + 1, next_slots, escrow_orig)

    def penance_previews(orig_r: int, orig_z: str, orig_h: int) -> Iterator[EquipmentState]:
        targets = {orig_r, 4 if orig_r < 4 else orig_r, 5 if v == 302 or allow_pc202_cycle4 else orig_r}
        for target_r in targets:
            yield mk(
                target_r,
                "PenanceEscrow",
                orig_h | (2 if target_r == 5 and is_fixed else 0),
                escrow_codec(orig_z),
                (orig_r, orig_z, orig_h),
            )
            if (target_r > orig_r or orig_r == 5) and target_r >= 4 and not is_fixed:
                yield mk(
                    target_r,
                    "PenanceEscrow",
                    orig_h,
                    escrow_codec(insert_grace(orig_z, v == 302 and not fault)),
                    (orig_r, orig_z, orig_h),
                )

    if escrow_orig is not None:
        orig_r, orig_z, orig_h = escrow_orig
        for nxt in penance_previews(orig_r, orig_z, orig_h):
            yield "PenanceStageUp", nxt
        yield "PenanceClaim", mk(grade, "Bag", flags, pack(encoded), None)
        yield "PenanceCancel", mk(orig_r, "Bag", orig_h, pack(orig_z), None)
        return

    yield "StorehouseTransfer", mk(c="Bag" if loc != "Bag" else "Storehouse")
    if loc != "Bag":
        return

    if is_accessory:
        for nxt in penance_previews(grade, encoded, flags):
            yield "PenanceDeposit", nxt
    elif v == 302:
        if flags & 1:
            yield "ShuraAbortCleanup", mk(h=flags & 6)
            grades: set[int] = set()
            for difficulty in (3, 4, 5):
                for rolled in {grade, min(grade + 1, 5)}:
                    if difficulty < 4:
                        grades.add(5 if grade == 5 else min(4, max(3, rolled)))
                    elif difficulty == 4:
                        grades.add(max(4, rolled))
                    else:
                        grades.add(rolled)
            for target_r in grades:
                candidates = {encoded}
                if target_r > grade and target_r >= 4 and not is_fixed:
                    candidates.add(insert_grace(encoded, not fault))
                for z in sorted(candidates):
                    new_h = (flags & 6) | (2 if is_fixed and target_r == 5 else 0)
                    yield f"ShuraPurify R{target_r}", mk(target_r, h=new_h, z=pack(z))
                    if target_r == 5 and not is_fixed and not (flags & 8):
                        idx = next((i for i, ch in enumerate(z) if ch in "ABX"), None)
                        if idx is not None:
                            yield "ShuraPurify reroll", mk(target_r, h=new_h, z=pack(swap(z, idx, "B")))
        else:
            yield "ManualDefile", mk(h=flags | 9)
            if not (flags & 4):
                yield "RandomDefile", mk(h=flags | 1)
            yield "ConstructDefiled", mk(h=flags | 1)

    if probe and v == 302:
        yield "RemoteLossyRoundtrip", mk(z=lossy(encoded))

    for ch in sorted(set(encoded) - set("_IF")):
        idx = encoded.index(ch)
        if ch in "ABX":
            yield "BlacksmithGraceTemper", mk(z=pack(swap(encoded, idx, "B" if ch == "A" else "A")))
            if probe and v == 302:
                yield "CrossRoleOffer ordinary", mk(z=pack(swap(encoded, idx, "X")))
        else:
            yield "BlacksmithOrdinaryTemper", mk(z=pack(swap(encoded, idx, "O")))
            if probe and v == 302 and grace_count(encoded) <= 1:
                for op in ("CrossRoleOffer Grace", "EditorPatch"):
                    yield op, mk(z=pack(swap(encoded, idx, "b")))


def seeds_scroll(version: int) -> Iterator[tuple[str, ScrollState]]:
    """Generate initial Machine B (scroll) states for PC `202` or `302`."""
    templates = ("1E82", "516D", "E604", "DD82", "D523_Shallow", "D523_Deep")[: 2 if version == 202 else 6]
    for tmpl in templates:
        for rev in (1, 2):
            for grade in (4, 3):
                for count in range(SCROLL_CAPACITY[grade], 1, -1):
                    specials = ("1", "A", "O") if grade == 4 else ("1", "O")
                    for spec in specials:
                        for src in ("ScrollDrop", "CoopReceive"):
                            yield (
                                f"{src} {tmpl} rev{rev} R{grade}",
                                (version, tmpl, grade, rev, 0, 0, pack("O" * (count - 2) + "S" + spec)),
                            )


def scroll_transitions(state: ScrollState, probe: bool, fault: bool) -> Iterator[tuple[str, ScrollState]]:
    """Enumerate outgoing Machine B (scroll) transitions."""
    v, tmpl, grade, rev, flags, migration, encoded = state
    occupied = 7 - encoded.count("_")

    def mk(a: int = grade, h: int = flags, z: str = encoded, b: int = migration) -> ScrollState:
        return (v, tmpl, a, rev, h, b, z)

    if v == 202:
        yield "Upgrade_202_to_302", (302, tmpl, grade, rev, flags, 0, encoded)
        if "1" in encoded and not (flags & 2):
            yield "202 Eye success", mk(4, flags | 2, encoded.replace("1", "A"))
            yield "202 Eye miss picker", mk(4)
        if grade == 3:
            new_h = flags | 2 if "1" in encoded else flags
            new_z = encoded.replace("1", "A") if "1" in encoded else insert_grace(encoded, False)
            yield "202 Merge R4", mk(4, new_h, new_z)
        if occupied < SCROLL_CAPACITY[grade]:
            yield "202 Add", mk(h=flags | 4, z=pack(swap(encoded, occupied, "O")))
        yield "202 Reroll", mk()
        if not (flags & 1):
            yield "202 Completion", mk(h=flags | 1)
        return

    for gate in (True, False):
        new_g = normalize_scroll_record(int(tmpl[:4], 16), 18, grade, grade, gate, 1, 1, 10, 1, 1, 1)[1]
        yield f"LoadNormalize {gate}", mk(new_g)

    if migration == 0:
        yield "MigrationA skipped/fail", mk(b=1)
        if grade == 4 and "1" in encoded:
            yield "MigrationA success", mk(h=flags | 2, z=encoded.replace("1", "A"), b=1)
    if migration == 1:
        for z in sorted({encoded, reflag(encoded)}):
            yield "MigrationB", mk(z=z, b=2)

    def fill(z: str, target_count: int) -> str:
        return pack(z.replace("_", "O", max(0, target_count - 7 + z.count("_"))))

    if not (flags & 1):
        yield "Completion_FirstClear", mk(h=flags | 1, z=fill(encoded, 6) if grade == 4 and "1" in encoded else encoded)
    if not (flags & 2) and "1" in encoded:
        target_g = min(grade + 1, 4 + (rev > 1))
        if target_g == 5 and tmpl in ("1E82", "516D"):
            yield "Eye empty pool", mk(target_g)
        yield "Eye success", mk(target_g, flags | 2, encoded.replace("1", "B"))
    if occupied < SCROLL_CAPACITY[grade] and encoded[occupied] == "_":
        yield "Add_Revision", mk(h=flags | 4, z=pack(swap(encoded, occupied, "O")))
    yield "ScrollReroll", mk()

    for target_g in range(grade + 1, 6):
        new_h = flags & ~4 if target_g == 5 else flags
        new_z = encoded
        enters_grace_branch = (grade == 3 and occupied - ("1" in encoded) < 5) or (
            fault and grade == 4 and occupied < 6
        )
        if enters_grace_branch:
            if target_g == 5 and tmpl in ("1E82", "516D"):
                yield "Merge pool fail", mk(target_g, new_h, fill(new_z, 6))
                if fault and grade == 4:
                    continue
            if "1" in new_z and grade == 3:
                new_z = new_z.replace("1", "A")
                new_h |= 2
            else:
                new_z = insert_grace(new_z, False)
        yield f"Merge R{target_g}", mk(target_g, new_h, fill(new_z, 5 if target_g == 4 else 6))

    if probe:
        yield "RemoteScrollUnpack", mk(z=lossy(encoded))
        if grade == 4 and "A" in encoded and "1" not in encoded and occupied < SCROLL_CAPACITY[grade]:
            yield "Hole then 25067FC", mk(z="1" + encoded[:-1])
        if grade == 3 and not grace_count(encoded) and "1" not in encoded:
            yield "R3 preexisting Grace", mk(z=pack(encoded.replace("S", "A")))


def run_bfs(
    machine: str,
    version: int,
    probe: bool = False,
    fault: bool = False,
    allow_pc202_cycle4: bool = False,
) -> dict[str, Any]:
    """Run exhaustive BFS to fixpoint for one machine configuration."""
    is_equipment = machine == "A"
    queue: deque[tuple[tuple[Any, bool], int]] = deque()
    seen: dict[tuple[Any, bool], tuple[tuple[Any, bool] | None, str]] = {}
    hits: Counter[str] = Counter()
    edges: Counter[str] = Counter()
    witness: dict[str, list[tuple[str, Any]]] = {}
    layers: Counter[int] = Counter()

    def record_edge(
        prev_key: tuple[Any, bool] | None,
        op: str,
        nxt_state: Any,
        depth: int,
        used_probe: bool,
    ) -> None:
        if depth > 40:
            raise AssertionError(f"BFS exceeded max depth 40 on {machine} {version}")
        edges[op.split()[0]] += 1
        encoded = nxt_state[6]
        bad: list[str] = []
        if grace_count(encoded) > 1:
            bad.append("DOUBLE")
        if "a" in encoded or "b" in encoded:
            bad.append("UNMARKED")
        if not is_equipment:
            if "1" in encoded and grace_count(encoded):
                bad.append("BOTH")
            if "1" in encoded and nxt_state[2] == 5 and not (nxt_state[4] & 2):
                bad.append("STUCK")
            if prev_key is not None and prev_key[0][2] > nxt_state[2]:
                bad.append("DOWN")
            if 7 - encoded.count("_") > SCROLL_CAPACITY[nxt_state[2]]:
                bad.append("OVER")

        for violation in bad:
            hit_key = f"{nxt_state[0]} {violation}"
            hits[hit_key] += 1
            op_key = f"{hit_key} {op.split()[0]}"
            for name in (hit_key, op_key):
                if name not in witness:
                    cursor = prev_key
                    path: list[tuple[str, Any]] = [(op, nxt_state)]
                    while cursor is not None:
                        parent, label = seen[cursor]
                        path.append((label, cursor[0]))
                        cursor = parent
                    witness[name] = path[::-1]

        key = (nxt_state, used_probe)
        if key not in seen:
            seen[key] = (prev_key, op)
            queue.append((key, depth))
            layers[depth] += 1

    seed_iter = seeds_equipment(version) if is_equipment else seeds_scroll(version)
    for op, nxt in seed_iter:
        record_edge(None, op, nxt, 1, False)

    while queue:
        cur_key, depth = queue.popleft()
        cur_state, used_probe = cur_key
        step_iter = (
            equipment_transitions(cur_state, probe and not used_probe, fault, allow_pc202_cycle4)
            if is_equipment
            else scroll_transitions(cur_state, probe and not used_probe, fault)
        )
        for op, nxt in step_iter:
            step_used_probe = used_probe or op.startswith(("Remote", "CrossRole", "Editor", "Hole", "R3 pre"))
            record_edge(cur_key, op, nxt, depth + 1, step_used_probe)

    suffix = "fault" if fault else "probe" if probe else "cycle4" if allow_pc202_cycle4 else "base"
    label = f"{machine} {version} {suffix}"
    if not fault and not probe and not allow_pc202_cycle4:
        expected_hits = set() if is_equipment else {"302 DOWN", "302 STUCK", "302 OVER"}
        assert set(hits) == expected_hits, f"{label}: unexpected hits {dict(hits)}"
    if fault:
        double_path = witness["302 DOUBLE"]
        assert len(double_path) == 2
        assert double_path[-1][0] == ("PenanceDeposit" if is_equipment else "Merge R5")
        assert double_path[0][0] == ("FreshDrop accessory_plain R4" if is_equipment else "ScrollDrop E604 rev1 R4")

    return {
        "label": label,
        "states": len(seen),
        "transitions": sum(edges.values()),
        "max_depth": max(layers),
        "fixpoint": True,
        "layers": dict(sorted(layers.items())),
        "edges": dict(edges),
        "hits": dict(hits),
        "witness": witness,
    }


def run_all_profiles() -> list[dict[str, Any]]:
    """Run all 11 canonical BFS profiles matching the Step 2 verification matrix."""
    results: list[dict[str, Any]] = []
    for machine in ("A", "B"):
        configs = [(302, False, False, False), (202, False, False, False), (302, False, True, False), (302, True, False, False), (202, True, False, False)]
        if machine == "A":
            configs.append((202, False, False, True))
        for version, probe, fault, cycle4 in configs:
            results.append(run_bfs(machine, version, probe=probe, fault=fault, allow_pc202_cycle4=cycle4))
    return results


def _verify_expected(results: list[dict[str, Any]]) -> None:
    for entry in results:
        label = entry["label"]
        expected = EXPECTED_PROFILES[label]
        assert entry["states"] == expected["states"], f"{label}: states {entry['states']} != {expected['states']}"
        assert entry["transitions"] == expected["transitions"], f"{label}: edges {entry['transitions']} != {expected['transitions']}"
        assert entry["max_depth"] == expected["max_depth"], f"{label}: max_depth {entry['max_depth']} != {expected['max_depth']}"
        assert set(entry["hits"]) == expected["hits"], f"{label}: hits {set(entry['hits'])} != {expected['hits']}"


def main() -> int:
    parser = argparse.ArgumentParser(description="Run PC 2.02 / 3.0.2.0 Grace & scroll lifecycle BFS state machines.")
    parser.add_argument("--json", type=Path, help="Optional output path for the full JSON report.")
    args = parser.parse_args()

    # Sanity checks matching `0x250000C` exact disassembly.
    assert normalize_scroll_record(0x1E82, 18, 5, 1, False, 0, 1, 10, 0, 11, 1) == (0x1E82, 4, 1, 1, 1, 10)
    assert normalize_scroll_record(1, 3, 5, 5, False, 1, 1, 10, 0, 11, 2)[0] == 0x516D516D

    results = run_all_profiles()
    _verify_expected(results)
    for entry in results:
        print(
            f"{entry['label']:<13} states={entry['states']:>6} "
            f"edges={entry['transitions']:>7} depth={entry['max_depth']:>2} "
            f"hits={entry['hits']}"
        )
    if args.json is not None:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
