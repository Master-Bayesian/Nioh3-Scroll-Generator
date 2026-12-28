"""Drive the actual supply command or source path against a rebuilt attack owner."""

from itertools import permutations, product

from coating import commands
from event_trigger import H, enable, load_items, new, tick, walk
from lab import check, p16, p32, u16, u32, write
from machine import ACTOR, SCRATCH, STACK, STATE, f, fl, q, same
from scene_contact import VITAL, init, lookup, strike
from scene_weapons import load_record
from status_factory import mirror, permit, pointer

ROW = 0x49A00000
PEAK = (0xCC42, 0x10DE, 0xD138, 0xD247, 0x3619, 0x47C2)


def start(vm):
    enable(vm)
    commands(vm, False)
    vm.buffer(ROW, 0x1000)
    import unicorn as u

    vm.arena.aux[0x25430C] = 0x30
    vm.uc.hook_add(u.UC_HOOK_CODE, vm.arena.alloc, begin=0x25430C, end=0x25430C)
    for k in (
        0xA80E84,
        0x22FB68C,
        0x22FBCA4,
        0x22FBDE4,
        0x3115AC,
        0x22FC5FC,
        0xA652B8,
        0x6F9118,
        0x22FAE18,
        0x22FCF0C,
        0x23004A4,
        0x2305560,
        0xD0C7F8,
        0x2304270,
        0x2303F9C,
        0x2305988,
        0x2305D84,
        0xA8977C,
        0x25430C,
        0x6F77F8,
        0x23211F8,
        0x232129C,
        0x250B02C,
        0x24F4B0,
        0x2313354,
        0x2323DB8,
        0x2323904,
        0x250274,
        0x2518C4,
        0x250308,
        0x6F9E54,
        0x25170C,
        0x2291124,
        0x1AFF5B8,
        0x1B3DADC,
        0x231190C,
        0x257EDC,
        0x1B3F956,
        0x356180,
        0x1DCADEC,
        0x580A20,
        0x1A2234,
        0x56DFC0,
        0x56E020,
        0x175DF0,
        0x32F458,
        0x3DB5F4,
        0x25FBB4,
        0x329038,
        0x303BAC,
        0x7C5888,
        0x252C04,
        0x252C84,
        0x252A28,
        0x252B64,
        0xAF8900,
        0x230B768,
        0xAB6438,
        0x23086D0,
        0x22FD60C,
        0x230BB6C,
        0x6F95F8,
        0x32B4E0,
        0x3033E4,
        0x59A4A4,
        0x3026F4,
        0x2324A7C,
        0x2320954,
        0x230E468,
        0x30264C,
        0x231D564,
        0x230F5D0,
        0x6F9088,
        0x348B00,
    ):
        permit(vm, k)
    tables = {
        int(r[0], 16): int(r[1], 16)
        for r in load_record("status-construction")["rows"]
        if r[1].startswith("0x")
    }
    for k in (0x312, 0x17D, 0x102, 0x2BF, 0x1D2, 0x347, 0x22F, 0x2E9):
        for off in (
            0,
            0x10,
            0x18,
            0x20,
            0x28,
            0x30,
            0x38,
            0x40,
            0x48,
            0x50,
            0x78,
            0x88,
            0xC8,
            0xE0,
            0xE8,
            0xF0,
            0xF8,
            0x100,
            0x108,
        ):
            mirror(vm, tables[k], off)
    return vm


def offer(vm, k):
    if not pointer(vm, H + 0x3D8):
        root = ROW + 0x300
        vm.put(root, q(root) * 3 + b"\0\1" + bytes(22))
        vm.put(H + 0x3D8, q(root) + q(0))
    vm.put(ACTOR + 0x106, b"\1")
    check(vm.run(0x6F77F8, rdx=ACTOR) == 0, "primary local actor class")
    item = vm.command_items[k]
    keys = [u32(item, t) for t in (0x114, 0x118, 0x11C) if u32(item, t)]
    direct = u16(item, 0x17E)
    check(bool(keys) != bool(direct), "exclusive source route")
    for command in keys:
        ctx = SCRATCH + 0x500
        vm.put(ctx, bytes(4) + p16(k) + bytes(2) + f(1.0) + bytes(64))
        vm.run(
            0x56E0F8,
            0x576652,
            rcx=command,
            rdx=ACTOR,
            r8=ACTOR,
            r9=ctx,
            rbp=STACK + 0x100,
            limit=220000,
        )
    if direct:
        vm.put(ROW, item)
        vm.run(
            0xA80FA4,
            0xA811C5,
            rsi=ROW,
            rdi=ACTOR,
            r15=k,
            r12=7,
            r13=0,
            rbp=STACK + 0x109,
            limit=220000,
        )


def clamp(vm):
    obj = next(p for k, p in walk(vm, H) if k == 0x2BF)
    before = pointer(vm, VITAL + 0x58)
    maximum = pointer(vm, VITAL + 0x50)
    cap = fl(fl(maximum) * vm.fp(obj + 0xAC))
    if before > cap:
        vm.run(0x1877D8, rcx=H)
        vm.run(0x231D564, 0x6F90C5, rcx=obj, rdx=H, stack=STACK - 8, stop_sp_delta=-0xE8)
        check(0x6F9088 in vm.history and 0x6F9118 in vm.history, "original life store")
        vm.put(H + 8, p32(0x1E))
    check(
        pointer(vm, VITAL + 0x58) == min(before, int(cap)),
        ("life cap", before, cap, pointer(vm, VITAL + 0x58)),
    )


def details(vm):
    return [
        [
            hex(k),
            hex(u16(vm.peek(p + 0x74, 2))),
            hex(u16(vm.peek(p + 0x18, 2))),
            vm.fp(p + 0x20),
            vm.val(p + 0xA8) if k == 0x102 else vm.fp(p + 0xA8),
            vm.fp(p + 0xAC),
            bool(vm.peek(p + 0x15, 1)[0] & 8),
        ]
        for k, p in walk(vm, H)
    ]


def factors(vm):
    return [vm.fp(H + o) for o in (0x3C, 0x40, 0x44, 0x78, 0x7C, 0x80, 0x88, 0xD4)]


def audit(vm):
    """Observe native multiplier accumulators and the immediately following two products."""
    import unicorn as u

    samples = {}

    def point(uc, ip, n, data):
        bp = vm.reg_get("rbp")
        samples[ip] = [vm.fp(bp + i) for i in (-0x40, -0x3C, -0x30, -0x2C)] + [
            vm.xmm(10),
            vm.xmm(13),
        ]

    for site in (0x69CB58, 0x69CB77, 0x69CBD8, 0x69CC4F, 0x69D05F, 0x69D094):
        vm.uc.hook_add(u.UC_HOOK_CODE, point, begin=site, end=site)
    return samples


def merge(values, x):
    a, b = values
    return [fl(a + fl(x - 1)), b] if x >= 1 else [a, fl(x * b)]


def verify(samples, m):
    init, one, second, third, c, d = [
        samples[k] for k in (0x69CB58, 0x69CB77, 0x69CBD8, 0x69CC4F, 0x69D05F, 0x69D094)
    ]
    check(one[:4] == merge(init[:2], m[6]) + init[2:4], "physical-only change")
    check(second[:4] == one[:4], "no event flags")
    check(third[:4] == merge(second[:2], m[5]) + merge(second[2:4], m[5]), "both channels")
    for i in (0, 1):
        same(d[4 + i], fl(c[4 + i] * fl(c[i * 2] * c[2 * i + 1])), "accumulator merge")
    return [init[:4], one[:4], third[:4], c, d[4:]]


def main():
    vm = start(init())
    load_items(vm)
    samples = audit(vm)
    checks = []
    curves = []
    for k, power in product((0x10DE, 0xD247), (0, 1, 150, 413, 558, 635, 900, 1400)):
        new(vm, 0)
        vm.put(STATE + 0x1C4, p32(power))
        vm.put(VITAL + 0x25A8 + 0x1C4, p32(power))
        offer(vm, k)
        if k == 0xD247:
            clamp(vm)
        tick(vm)
        p = next(r for r in details(vm) if int(r[0], 16) in (0x312, 0x2BF))
        base, coefficient, other = (
            (fl(400 * fl(0.001)), 2, fl(1.4)) if k == 0x10DE else (0.5, 10, fl(0.3))
        )
        slope = fl(fl(coefficient * fl(0.01)) * fl(0.01))
        same(p[4], fl(1.0 + fl(base + fl(slope * power))), ("spell curve", hex(k), power))
        same(p[5], other, "comparison or cap")
        curves.append([hex(k), power, p])
    expected = (
        [
            550,
            633,
            832,
            743,
            1133,
            826,
            826,
            832,
            832,
            854,
            854,
            1123,
            1123,
            826,
            1133,
            1699,
            1699,
            2273,
        ],
        [
            489,
            563,
            740,
            661,
            896,
            681,
            681,
            740,
            740,
            760,
            760,
            999,
            999,
            681,
            896,
            1293,
            1293,
            1803,
        ],
    )
    records = []
    for style in (0, 1):
        paths = [
            (),
            *((k,) for k in PEAK),
            *permutations((0xCC42, 0x10DE), 2),
            *permutations((0xCC42, 0xD138), 2),
            *permutations((0x10DE, 0xD138), 2),
            *permutations((0xD247, 0x3619), 2),
            *permutations((0xD247, 0x47C2), 2),
            (0x10DE, 0xD138, 0x47C2, 0xD247),
        ]
        paths.extend(
            [
                (0x10DE, 0xD247),
                (0xD247, 0x10DE),
                (0xD138, 0x47C2, 0xCC42, 0x3619),
                (0xD247, 0x10DE, 0x47C2, 0xD138),
                (0x10DE, 0xD138, 0x47C2, 0xD247, 0xCC42),
                (),
            ]
        )
        for i, seq in enumerate(paths):
            _, hit = new(vm, style)
            power = vm.val(STATE + 0x1C4)
            check(power == 558 and pointer(vm, VITAL + 0x58) == 3716, "owner reset")
            for k in seq:
                offer(vm, k)
            capped = any(k == 0x2BF for k, p in walk(vm, H))
            if capped:
                clamp(vm)
            tick(vm)
            stats = details(vm)
            m = factors(vm)
            hp = pointer(vm, VITAL + 0x58)
            check(hp == (1114 if capped else 3716), "decision hp")
            r, h = lookup(vm, hit)
            samples.clear()
            final = [int(x) for x in strike(vm, r, h)[4][:3]]
            raw = [vm.raw_physical, vm.raw_elemental]
            if i == 0:
                baseline = raw
            f80, f88 = m[5:7]
            if i < len(expected[style]):
                check(final[2] == expected[style][i], (i, style, final))
            if i in (21, 22):
                check(final[2] == expected[style][-1], "extra pill / ordering")
            check(
                [int(x) for x in raw] == final[:2] and sum(final[:2]) == final[2],
                "split truncation",
            )
            check(
                abs(baseline[0] * (f80 + f88 - 1) - raw[0]) < 0.001
                and abs(baseline[1] * f80 - raw[1]) < 0.001,
                ("neutral factors", seq, raw),
            )
            if 0x10DE in seq and 0xCC42 in seq:
                check(sum(s[-1] for s in stats if s[0] == "0x312") == 1, "suppressed offer")
            if capped:
                check(sum(s[0] == "0x2bf" for s in stats) == 1, "exclusive cap")
            records.append([style, i, hit, list(map(hex, seq)), power, hp, stats, m, raw, final])
            checks.append(verify(samples, m))
    write(
        "peak-commands.json",
        dict(
            scope="Controlled inventory and unconditional successful, unscaled command entries. After the 2BF clamp store the next status frame uses the original equipped snapshot. No post-notification full equipment refresh, supply gate, probability or animation time inferred.",
            columns="style case contact items jutsu hp live factors raw channels".split(),
            status="class source tag remaining payload_a8 payload_ac suppressed".split(),
            factor_offsets="3c 40 44 78 7c 80 88 d4".split(),
            curves=curves,
            rows=records,
            intermediate=checks,
            intermediate_columns="entry_69cb58 after_physical after_both factors_and_inputs products".split(),
        ),
    )
    write("peak-commands-native.json", vm.receipt())
    print("PASS", len(records), len(curves))


if __name__ == "__main__":
    main()
