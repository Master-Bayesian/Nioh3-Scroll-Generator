"""Rebuild two placed opponents at a controlled level and compare historical fixed packets."""

import json
import struct

from encounter_levels import PLACE
from enemy_builder import resistance, tables
from lab import OP, check, digest, f32, read, u32, write
from level_context import force
from machine import STATE, Lab
from placed_enemy import A, prepare
from scenario_index import LIB
from site_profiles import setup
from status_factory import permit
from vitals import limits

TARGETS = ((741, 4), (741, 0))
CROWS = (601, 257)
OLD = OP / "crates/nioh3-runtime/src/combat_context"
PINS = (
    "31551c9c24a45d2e21e10a9b0fcd7d284d9b607886febac6294d1c9004bdab67",
    "fb63c5333134f13bad2e3e05dcedb03fcb3d4251491e3eb5c083230b979f68c4",
    "522b5ef8786915932b681d21cf2c43a718d94d9497b178afe3bc643917ea1d37",
)


def u64(b, i=0):
    return struct.unpack_from("<Q", b, i)[0]


def legacy():
    paths = sorted(LIB.glob("*/benchmark_target.bin"))
    seals = {digest(p.read_bytes()) for p in paths}
    print("target sources", len(paths), seals, flush=True)
    check(len(paths) == 45 and seals == {PINS[0]}, "legacy target streams")
    raw = read(paths[0], PINS[0])
    check(raw[:8] == b"N3FOE001", "opponent format")
    actor = u64(raw, 24)
    words = {}
    pos = 36

    def add(a, b):
        for k, x in enumerate(b, a):
            check(k not in words or words[k] == x, "conflicting field")
            words[k] = x

    for _ in range(u32(raw, 32)):
        at, n = struct.unpack_from("<QI", raw, pos)
        add(at, raw[pos + 12 : pos + 12 + n])
        pos += 12 + n
    check(pos == len(raw), "length")

    def extract(a, n):
        return bytes(words[a + i] for i in range(n))

    owner = u64(extract(actor + 0x3A0, 8))
    alt = json.loads(read(OLD / "reaper_held_pc202.json", PINS[1]))
    check(
        alt["roots"]["target_stat"] == alt["roots"]["target_owner"] + 0x25A8, "second embedded stat"
    )
    basis = read(OLD / "pc202_benchmark_stats.bin", PINS[2])
    check(len(basis) == 4 * 2345, "historical stride")
    table = {u64(basis, i): basis[i + 8 : i + 8 + 0x900] for i in range(0, len(basis), 2345)}
    out = []
    for idx in (0, 1):
        if idx == 1:
            actor = alt["roots"]["target_actor"]
            owner = alt["roots"]["target_owner"]
            words.clear()
            for r in alt["fields"]:
                if r.get("kind") == "benchmark" and "bits" in r:
                    add(r["at"], bytes.fromhex(r["bits"]))
        if idx:
            ref = table[owner + 0x25A8]
        else:
            # The packaged opponent rebases its owners. Match retained data rather than a stale pointer.
            at = owner + 0x25A8
            selected = [
                r
                for r in table.values()
                if all(
                    r[k : k + n] == extract(at + k, n)
                    for k, n in ((0x18, 8), (0x24, 32), (0x1C0, 98), (0x224, 1432))
                )
            ]
            check(
                len(selected) == 3
                and u32(extract(at + 0x20, 4)) == 1350
                and all(u32(row, 0x20) == 0 for row in selected),
                "packaged vs embedded STAT+20",
            )
            ref = selected[0]
        vals = [u32(ref, t) for t in (24, 28, 36, 456)]
        print("prior", idx, vals, flush=True)
        maximum = u64(extract(owner + 0x50, 8))
        current = u64(extract(owner + 0x58, 8))
        ki = f32(extract(owner + 0xAC, 4))
        obs = extract(actor, 1)[0]
        out.append(
            dict(base=vals, maximum=maximum, current=current, current_ki=ki, type_byte=obs, ref=ref)
        )
    return out


def create():
    vm = Lab()
    setup(vm)
    tables(vm)
    for a in (0x5877B4, 0x1AF0F38):
        permit(vm, a)
    return vm


def placed(vm, loc, level=0, grade=None):
    r = vm.sites[loc]
    (m,) = vm.atlas.files[loc[0]]
    mission = vm.atlas.missions[m]
    force(vm, mission, level)
    vm.events.clear()
    vm.put(A + 0xF8, PLACE.to_bytes(8, "little"))
    vm.put(PLACE, r)
    j, m_id, actual, role, marker, v, stats = prepare(vm, loc, grade=grade)
    group = vm.run(0x5383AC, rcx=A)
    lim = limits(vm, group=group)
    panel = resistance(vm, j, 4)
    return dict(
        loc=loc,
        placement=u32(r),
        template=j,
        entity=u32(r, 4),
        mission=m_id,
        requested=level,
        resolved=actual,
        role=role,
        group=group,
        base=stats[:4],
        limits=lim[:2],
        panel=panel,
        flags=marker,
        scale=v,
        events=vm.events.copy(),
    )


def main():
    ref = legacy()
    vm = create()
    cases = []
    for idx, loc in enumerate(TARGETS):
        old = ref[idx]
        prior = old.pop("ref")
        print("historical", old, flush=True)
        current = []
        for lv in (0, 564, 565, 566, 0, 565):
            s = placed(vm, loc, lv)
            print("current", idx, lv, s["resolved"], s["base"], s["limits"], flush=True)
            check(
                s["template"] == CROWS[idx] and s["mission"] == 25 and s["resolved"] == (lv or 1),
                "placement",
            )
            current.append(s)
        check(current[0] == current[4] and current[2] == current[5], "forced round trip")
        actual = current[2]
        check(actual["entity"] * 16 % 256 == old["type_byte"], "actor low bits")
        check(
            actual["base"][:3] == old["base"][:3]
            and actual["limits"] == [old["maximum"], old["base"][1]],
            "anchor",
        )
        check(actual["base"][3] == old["base"][3] + 97, "defense drift")
        changes = []
        for i in range(21):
            for j in range(8):
                off = 0x224 + 32 * i + 4 * j
                if prior[off : off + 4] != vm.peek(STATE + off, 4):
                    changes.append([i, j * 4, f32(prior, off), vm.fp(STATE + off)])
        print("changes", changes[:8], len(changes), flush=True)
        check(len(changes) == 1 and changes[0][:2] == [5, 8], "one channel shift")
        cases.append(
            dict(previous=old, unforced=current[0], levels=current[1:4], changed_fields=changes)
        )
    write(
        "training-targets.json",
        dict(
            scope="Comparison at an explicit local level. The previous runtime descriptions retain only partial identity. Matching is circumstantial. No automatic level, observed placement in play, or current resource assumption.",
            seals=PINS,
            samurai_record_20={"package": 1350, "comparison_rows": 0},
            columns="hp ki attack defense".split(),
            cases=cases,
        ),
    )
    write("training-targets-native.json", vm.receipt())


if __name__ == "__main__":
    main()
