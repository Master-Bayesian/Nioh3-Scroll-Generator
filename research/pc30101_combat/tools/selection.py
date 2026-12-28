"""Check the current candidate loop, its child tree, all 16 families and conditional hits."""

import json
from collections import Counter, defaultdict

from arts import ARTS, CONSUMER, EMITTER, FRAME, ONE, WEAPON, branch, emitted
from groups import add, clear, dispatch
from lab import RECORDS, check, p16, p32, u16, u32, write
from machine import (
    ACTOR,
    BANK,
    MANAGER,
    NODE,
    PACKET,
    SCRATCH,
    STACK,
    STATE,
    Lab,
    f,
    fl,
    q,
    same,
)
from resources import RULE, extras

FAMILIES = (
    0x1909,
    0x5FFF,
    0x6E73,
    0x5455,
    0x5095,
    0x1C17,
    0x2D3F,
    0x72B1,
    0x5E1B,
    0x27C,
    0xD2F,
    0x17D6,
    0x4E6,
    0x2552,
    0x1302,
    0x33C9,
)


def build_index(vm):
    edges = defaultdict(list)
    rows = vm.ar.rows(351, 196)
    for b in rows:
        for off in (0x70, 0x74, 0x78):
            if u16(b, off):
                edges[u16(b, off)].append(u16(b, 24))
    head = NODE + 0x80
    vm.put(RULE + 0x38, q(NODE))
    vm.put(NODE, q(head) + q(len(edges)))
    vm.put(head + 0x19, b"\x01")
    keys = sorted(edges)

    def make(lo, hi, parent):
        if hi == lo:
            return head
        i = (lo + hi) // 2
        ptr = NODE + 0x100 + i * 0x40
        a = make(lo, i, ptr)
        b = make(i + 1, hi, ptr)
        vm.put(ptr, q(a) + q(parent) + q(b) + b"\x00\x00" + p16(keys[i]) + p16(edges[keys[i]][0]))
        return ptr

    vm.put(head + 8, q(make(0, len(keys), head)))
    for r in rows:
        k = u16(r, 24)
        found = vm.run(0x1DC2F88, rcx=RULE, rdx=k) & 0xFFFF
        check(found == (edges.get(k) or [0])[0], ("child map", hex(k), hex(found), edges.get(k)))
    return edges


def generated(vm):
    ref = json.loads((RECORDS / "martial.json").read_bytes())
    for a in (0x1DC2F88, 0x1CE14A8):
        vm.allow(a)
    for a, b in (
        (0x31AD98, 0x31AE71),
        (0x1B5D1A2, 0x1B5D1D2),
        (0x1CE196C, 0x1CE19B7),
        (0x319FE4, 0x31A001),
        (0x25096A8, 0x2509735),
    ):
        vm.allow(a, b)
    edges = build_index(vm)
    bins = defaultdict(list)
    excluded = []
    for row in vm.ar.rows(282, 416):
        if row[0x182] == 1:
            family = u32(row, 0x58)
            idx = vm.run(0x31AD98, rcx=family)
            if family not in FAMILIES:
                check(idx == 0xFFFFFFFF, ("unexpected family", family, idx))
                excluded.append([hex(u16(row, 0x152)), hex(family)])
                continue
            check(
                idx < len(FAMILIES) and FAMILIES[idx] == family, ("melee family", hex(family), idx)
            )
            bins[idx].append(u16(row, 0x152))
    check(len(bins) == 16, "family count")
    data = {}
    print("unassigned", len(excluded), excluded[:6], flush=True)
    for i, item_keys in sorted({**bins, 0xFFFFFFFF: []}.items()):
        vec = SCRATCH + 0x10000
        vm.put(FRAME - 0x20, q(vec) + q(vec) + q(vec + 0x2000))
        vm.put(vec, bytes(0x2000))
        vm.run(
            0x25096A8,
            0x2509735,
            limit=120000,
            rbp=FRAME,
            rbx=vec,
            r12=i,
            r13=0,
            rsi=MANAGER,
            rdi=0,
            r15=1191,
        )
        used = vm.reg_get("rbx") - vec
        check(0 <= used <= 0x2000 and used % 2 == 0, "selection vector")
        actual = [hex(u16(vm.peek(vec + j, 2))) for j in range(0, used, 2)]
        expected = [r[0] for r in ref["rows"] if r[3] == i and r[8]]
        check(actual == expected, ("candidate loop", i, actual, expected))
        if i == 0xFFFFFFFF:
            continue
        data[i] = dict(
            token=hex(FAMILIES[i]),
            item_count=len(item_keys),
            item_keys=[hex(k) for k in item_keys],
            skill_count=len(actual),
            candidates=actual,
        )
    print(
        "selector",
        len(edges),
        sum(map(len, bins.values())),
        sum(v["skill_count"] for v in data.values()),
        flush=True,
    )
    return dict(
        families=data,
        unassigned=excluded,
        marked_children=len(edges),
        shared_children={hex(k): [hex(a) for a in v] for k, v in edges.items() if len(v) > 1},
    )


def combine(vm, keys, raw=200):
    clear(vm)
    vm.put(BANK, bytes(0x4000))
    for k in keys:
        add(vm, k, raw)
    dispatch(vm)


def conditioned(vm):
    vm.allow(0xAC383C, 0xAC3847, "martial classification")
    vm.allow(0x69D146, 0x69D19E, "non-Hell weapon melee")
    vm.allow(0x69E057, 0x69E0A5, "crucible weapon")
    vm.allow(0x69E607, 0x69E707, "modified and non-Hell art terms")
    zero = {"r14": PACKET, "rsi": STATE, "xmm8": 1.0, "xmm15": 0.0, "rbp": FRAME, "rdi": 0}
    combine(vm, (0xB762, 0x1A25, 0x2F6E, 0xDF90, 0x5049, 0x80BD))
    d = fl(0.2)
    for n in (0x2C, 0x17C, 0x34, 0x30, 0x1C, 0x18):
        same(vm.fp(BANK + n), d, "group bridge")
    counts = Counter()
    samples = []
    for r in vm.ar.rows(351, 196):
        k = u16(r, 24)
        art = bool(k and not r[0xB9])
        hell = bool(u32(r, 28) & 0x8000)
        mod = bool(u16(r, 36) and not hell and art)
        for weapon in (0, 1):
            for blocked in (0, 1):
                vm.put(PACKET + 0x136, p16(k))
                vm.put(PACKET + 0x148, p32(0x3C2E if blocked else 0))
                vm.put(PACKET + 0x29A, bytes((weapon, hell)))
                vm.put(PACKET + 0x288, b"\x01")
                non = not weapon and not hell and not blocked
                v = []
                for start, end, cond in ((0x69D146, 0x69D19E, non), (0x69E057, 0x69E0A5, weapon)):
                    vm.run(start, end, **zero, frame={0x30: ONE, 0x38: ONE})
                    same(vm.fp(STACK + 0x30), fl(1 + d * bool(cond)), ("weapon", k, start))
                    same(vm.fp(STACK + 0x38), vm.fp(STACK + 0x30), "weapon elemental")
                    v.append(round(vm.fp(STACK + 0x30), 3))
                vm.put(FRAME + 0x40, ONE)
                vm.put(FRAME - 0x80, ONE)
                vm.run(0x69E607, 0x69E707, **zero, frame={0x30: ONE, 0x38: ONE}, r15=k)
                for p, num in (
                    (STACK + 0x30, mod + int(non and art)),
                    (STACK + 0x38, mod + int(non and art)),
                    (FRAME - 0x80, int(non and art)),
                    (FRAME + 0x40, int(mod)),
                ):
                    same(
                        vm.fp(p),
                        fl(1 + d * num),
                        ("art terms", hex(k), weapon, blocked, art, mod, hex(p)),
                    )
                    v.append(round(vm.fp(p), 3))
                if k in (0x606, 0x6EB6, 0xCCF6, 0x5E25, 0x970E, 0xB539, 0x578B) and not blocked:
                    samples.append([hex(k), weapon, int(hell), int(art), int(mod), *v])
                counts["conditional_scenarios"] += 1
        counts["martial_class"] += int(art)
        counts["variation_class"] += int(mod)
    print("conditions", counts, flush=True)
    return dict(
        counts=counts,
        raw=200,
        columns=[
            "skill",
            "crucible",
            "hell",
            "martial",
            "variation",
            "B762",
            "1A25",
            "HP_2F6E_5049",
            "elemental_2F6E_5049",
            "Ki_DF90",
            "status_80BD",
        ],
        samples=samples,
    )


def chain(vm):
    vm.put(WEAPON, p32(1))
    vm.put(WEAPON + 0xF68, b"\x01")
    vm.put(WEAPON + 0x14, p32(99900))
    vm.put(WEAPON + 0x30, b"\x05")
    stats = Counter()
    cases = []
    findings = []
    keys = json.loads((RECORDS / "martial.json").read_bytes())
    for row in keys["rows"]:
        k = int(row[0], 16)
        for link in row[13]:
            w = int(link, 16)
            flags = emitted(vm, k, w)
            check(flags == (0, int(row[9]), 1), "packet link")
            factors = branch(vm, k, *flags[1:])
            label = (
                "hell_preempts"
                if flags[1]
                else "physical_element"
                if factors[0] > 1
                else "Ki"
                if factors[2] > 1
                else "neutral"
            )
            stats[label] += 1
            if k == w:
                stats["own_" + label] += 1
            if label in ("neutral", "hell_preempts") or k == 0x40BA:
                cases.append(
                    [
                        hex(k),
                        row[2],
                        hex(w),
                        int(flags[1]),
                        int(flags[2]),
                        row[11],
                        label,
                        [round(x, 6) for x in factors],
                    ]
                )
            findings.append((link, label))
    links = keys["candidate_matches"]
    for p in links:
        hist = {channel_name for k, channel_name in findings if k == p}
        stats["no_enhanced_link"] += int(not (hist & {"physical_element", "Ki"}))
        stats["mixed_channel"] += int({"physical_element", "Ki"} <= hist)
    print("linked", stats, cases[:6], flush=True)
    return dict(
        checks=len(findings),
        counts=stats,
        exceptions=cases,
        no_enhanced_link=[
            p
            for p in links
            if not any(
                k == p and channel_name in ("physical_element", "Ki")
                for k, channel_name in findings
            )
        ],
    )


def all_arts(vm):
    for a in (0x1CB4F7C, 0x599F78, 0x599F98):
        vm.allow(a)
    vm.put(ACTOR + 0x2D90, q(STATE))
    vm.put(PACKET + 0x1C8, q(NODE))
    vm.put(NODE + 0x3B0, q(NODE + 0x800))
    vm.put(ACTOR + 0x2DF4, f(0))
    groups = (0x62C5, 0x4BBD, 0x869D, 0x9BE7, 0xBD23)
    channel_data = []
    for mask in range(32):
        enabled = [g for n, g in enumerate(groups) if mask >> n & 1]
        combine(vm, enabled)
        for action in (0, 0.25):
            vm.put(PACKET + 0x178, f(action))
            vm.put(FRAME - 0x80, ONE)
            vm.put(FRAME + 0x40, ONE)
            slots = ACTOR + 0x37C8
            for i in range(6):
                vm.put(slots + 0x1A + 0x30 * i, p16(i))
                vm.put(slots + 0x24 + 0x30 * i, f(2.0) + f(10.0) + f(0))
            vm.run(
                *ARTS,
                rbp=FRAME,
                rsi=STATE,
                r14=PACKET,
                xmm8=1.0,
                xmm15=0.0,
                frame={0x30: ONE, 0x38: ONE, 0x40: q(ACTOR)},
            )

            def boost(index):
                return fl(0.2) if action and mask >> index & 1 else 0.0

            hp = fl(1 + fl(action + boost(0)))
            elem = fl(fl(1 + boost(2)) + fl(hp - 1))
            ys = []
            for a, b in [
                (STACK + 0x30, hp),
                (STACK + 0x38, elem),
                (FRAME - 0x80, fl(1 + boost(1))),
                (FRAME + 0x40, fl(1 + boost(3))),
            ]:
                same(vm.fp(a), b, (mask, action, hex(a)))
                ys.append(round(vm.fp(a), 5))
            for i in range(6):
                same(
                    vm.fp(slots + 0x24 + 0x30 * i), fl(2 + fl(10 * boost(4))) if i else 2.0, "meter"
                )
            channel_data.append([mask, action, *ys, vm.fp(slots + 0x54)])
    return dict(
        groups=[hex(g) for g in groups],
        raw=200,
        columns=["mask", "input", "physical", "elemental", "ki", "status", "meter_2_of_10_after"],
        rows=channel_data,
    )


def main():
    vm = Lab()
    extras(vm)
    vm.allow(0x3F3190)
    for span in (EMITTER, CONSUMER, ARTS):
        vm.allow(*span)
    data = generated(vm)
    data["packet_chain"] = chain(vm)
    data["conditional"] = conditioned(vm)
    data["arts_terms"] = all_arts(vm)
    write("selection.json", data)
    write("selection-native.json", vm.receipt())


if __name__ == "__main__":
    main()
