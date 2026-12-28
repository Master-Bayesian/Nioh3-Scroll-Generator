"""Rebuild available spells from physical slots, current progress and acquired subtype flags."""

from itertools import permutations, product

from attributes import CONTROL, MEMORY
from core_keys import attach, rank
from cores import SLOTS, fixture, stage
from lab import check, p16, p32, u16, u32, write
from machine import ACTOR, BANK, PLAYER, STACK, q
from scene_contact import arm, init
from spirit_actor import SpiritArena
from stat_builder import BACKPACK, SHARED
from status_factory import permit, pointer
from supply_counts import KINDS

AUX = 0x4F000000
SELECT = BACKPACK + 0x23B6B8
PREP = BACKPACK + 0x1E0AD0
ROW = BACKPACK + 0x10
DS = 0x23B7A0
OWN = 0x23B6E0


def enable(vm):
    attach(vm)
    check(
        pointer(vm, 0x4EB9DB0) == SHARED and pointer(vm, SHARED) == BACKPACK, "physical inventory"
    )
    for k in (
        0x71F290,
        0x71DCE4,
        0x71DD34,
        0x3489A8,
        0x71FBD8,
        0x71FD98,
        0x71FAD4,
        0x71FBAC,
        0x71F9C4,
        0x23FE76C,
        0x317A18,
        0x317AD4,
        0x7217DC,
        0x7218A4,
        0x346D04,
        0x346D2C,
        0x3029AC,
        0x565B8,
        0x2630A4,
        0x2630C8,
        0x71DB30,
        0x71DAF8,
        0x71DB9C,
        0x71F708,
        0x348948,
        0x3489D0,
        0x1C75ECC,
        0x3469EC,
        0x348148,
        0x347ECC,
        0x583754,
        0x583A78,
        0x5839E0,
        0x4B4BB4,
        0x1BE7E22,
        0x1BE7E34,
        0x583A0C,
        0x1BE7E5C,
        0xB03568,
        0x1A2234,
        0x211024,
        0x7165F0,
        0x1BE6E02,
        0x316B7C,
    ):
        permit(vm, k)
    vm.allow(0x1BE7AB2, 0x1BE7ACC, "carried flag tree rotation")
    permit(vm, 0x1AF69A6)
    vm.allow(0x7166B4, 0x7166DF, "stack choice")
    vm.buffer(AUX, 0x20000)
    vm.put(MEMORY + 0x3F96A0, q(CONTROL))
    vm.spirit_heap = SpiritArena(vm)
    for off, n, size in KINDS.values():
        vm.put(BACKPACK + off + n * size, q(n))
    vm.put(SELECT, b"\xff" * 32)
    return vm


def flags(vm, at, keys):
    # One hash bucket per test collection. Follow the same head, tail and predecessor ABI.
    keys = sorted(set(keys))
    check(len(keys) <= 16, "flag pool")
    b = BACKPACK + at
    root = AUX + (0x4000 if at == DS else 0x6000)
    vm.put(b, q(0) + q(root) + q(len(keys)) + q(root + 0x100) + bytes(16) + q(0) + q(1))
    ptr = [root + 0x200 + 32 * i for i in range(len(keys))]
    vm.put(root + 0x100, q(ptr[0] if ptr else root) + q(ptr[-1] if ptr else root))
    for i, (k, a) in enumerate(zip(keys, ptr, strict=True)):
        vm.put(
            a,
            q(root if i + 1 == len(ptr) else ptr[i + 1])
            + q(root if not i else ptr[i - 1])
            + p16(k)
            + b"\1"
            + bytes(13),
        )
    for k in keys:
        check(
            vm.run(0x317A18 if at == DS else 0x583754, rcx=BACKPACK, rdx=k) & 255, "observed marker"
        )


def seed(vm, slots, magic, *, stage_id=5, active=True, convert=False, double=False):
    vm.constant(0x4EADBC8, q(AUX), "one active player for prepared lookup")
    vm.put(AUX + 0x1360, q(ACTOR))
    check(vm.run(0x1A2234, rcx=0) == ACTOR, "current owner resolution")
    stage(vm, stage_id)
    vm.put(PLAYER + 0xAC, p32(magic))
    vm.put(BANK + 0x781, bytes([convert, double]))
    vm.put(BACKPACK + 8, q(12000))
    vm.put(SELECT, b"\xff" * 32)
    vm.put(ROW, bytes(240 * 8))
    vm.put(PREP, bytes(232 * 200))
    known = set()
    outputs = set()
    for i, (s, b) in enumerate(sorted(slots.items())):
        check(len(b) == 232 and s in range(8), "packed core")
        serial = q(1001 + s)
        vm.put(ROW + 240 * i, b[:40] + serial + b[48:] + bytes(8))
        vm.put(SELECT + s * 4, p32(i))
        row = vm.cores[u16(b)]
        known.add(u16(row, 12))
        outputs.update((u16(row, 24), u16(row, 28)))
        check(vm.run(0x346D04, rcx=SHARED, rdx=s) == ROW + 240 * i, "physical position")
    marked = (
        known
        if active is True
        else set()
        if active is False
        else {u16(vm.cores[k], 12) for k in active}
    )
    flags(vm, DS, marked)
    flags(vm, OWN, outputs - {0})


def rebuild(vm):
    vm.run(0x71F290, rcx=SHARED, stack=STACK - 0x5008, limit=4000000)
    check(not vm.spirit_heap.active and pointer(vm, 0x4EB9DB0) == SHARED, "tree release")
    out = []
    table = vm.peek(PREP, 232 * 200)
    for i in range(200):
        row = table[232 * i : 232 * (i + 1)]
        if u16(row):
            out.append(
                [
                    i,
                    hex(u16(row)),
                    u32(row, 4),
                    hex(u32(row, 24)),
                    int.from_bytes(row[40:48], "little"),
                ]
            )
    return out


def run_case(
    vm, slots, magic=82, stage_id=5, active=True, convert=False, double=False, previous=None
):
    seed(vm, slots, magic, stage_id=stage_id, active=active, convert=convert, double=double)
    for i, (k, on) in enumerate((previous or {}).items()):
        vm.put(PREP + i * 232, p16(k) + p16(k) + p32(777) + bytes(16) + p32(0x200000 + 0x1000 * on))
    donors = []
    claims = {}
    for i, (s, b) in enumerate(sorted(slots.items())):
        k = u16(b)
        desc = vm.cores[k]
        own = active if isinstance(active, bool) else k in active
        yin = s >= 2 and not convert
        key = u16(desc, 28 if yin else 24)
        qty = u16(desc, (72 if yin else 64) + 2 * int(not own))
        if s >= 2 and convert:
            qty = (qty + 1) // 2
        if s < 2 and double:
            qty = (qty * 2) & 65535
        base = rank(vm, b)[0]
        addr = ROW + 240 * i
        admitted = vm.run(0x71FBD8, rcx=s, rdx=addr) & 255
        check(vm.run(0x71FDDC, rcx=addr) == base, "rank score")
        got = vm.run(0x71FAD4, rcx=u16(desc, 12), rdx=s, r8=int(own), r9=ACTOR) & 65535
        check(got == qty, ("quantity", s, hex(k), qty, got, active, convert, double))
        if key not in claims or claims[key][0] < base:
            claims[key] = (base, s)
        donors.append([s, hex(k), own, hex(key), qty, base, admitted])
    want = []
    for s, k, own, key, n, base, admitted in donors:
        code = int(key, 16)
        expected = bool(
            (own or (s >= 2 and not convert)) and magic >= SLOTS[s] and claims[code][1] == s
        )
        check(admitted == expected, ("eligible", donors, s, magic, convert, double, expected))
        if admitted and code:
            want.append([key, n])
    out = rebuild(vm)
    check([r[1:3] for r in out] == want, ("rebuild", donors, magic, want, out))
    for i, r in enumerate(out):
        k = int(r[1], 16)
        ok = (previous or {}).get(k, True)
        check(
            r[0] == i and r[4] == 12000 + i and (int(r[3], 16) & 0x1000) == 0x1000 * ok,
            ("row controls", r, i, previous),
        )
        available = vm.run(0x23FE76C, rcx=SHARED, rdx=k, limit=150000)
        check(available == r[2], ("active charge basis", r, available))
    return [stage_id, magic, int(convert), int(double), donors, out]


def pairs(vm):
    from collections import defaultdict

    groups = defaultdict(list)
    for k, r in vm.cores.items():
        if u16(r, 28):
            groups[u16(r, 28)].append(k)
    return {k: v for k, v in groups.items() if len(v) > 1}


def main():
    vm = enable(init())
    arm(vm, "0x600000184")
    basic = []
    duplicates = []
    caps = []
    controls = [run_case(vm, {})]
    for k in sorted(vm.cores):
        for slot, active in product((0, 2), (True, False)):
            case = run_case(vm, {slot: fixture(k)}, active=active)
            basic.append(case)
    print("base", len(basic), sum(bool(r[-1]) for r in basic), flush=True)
    by_key = pairs(vm)
    check(len(by_key) == 13 and all(len(p) == 2 for p in by_key.values()), "shared keys")
    for key, (a, b) in sorted(by_key.items()):
        for first, last in permutations((a, b)):
            for da, db, flag in (
                (0, 0, True),
                (1, 0, True),
                (0, 1, True),
                (0, 1, {first}),
                (0, 0, {last}),
            ):
                bundle = {2: fixture(first, 200 - da), 7: fixture(last, 200 - db)}
                duplicates.append(run_case(vm, bundle, active=flag))
    print("duplicates", len(duplicates), flush=True)
    for magic, st, order in product(
        (0, 4, 5, 6, 7, 9, 10, 14, 15, 24, 25, 39, 40), (1, 2, 3, 4, 5), (0, 1)
    ):
        src = [fixture(0xA688, 200, 5, 99), fixture(0x2E00, 198, 5, 100)]
        caps.append(run_case(vm, {2: src[order], 7: src[1 - order]}, magic, st))
    for s in range(8):
        for magic in sorted({max(0, SLOTS[s] - 1), SLOTS[s]}):
            controls.append(run_case(vm, {s: fixture(0x6D36)}, magic))
    for active, cv, db in product((False, True), repeat=3):
        controls.append(
            run_case(
                vm,
                {0: fixture(0x5FF7), 1: fixture(0x2E00), 2: fixture(0xA688), 5: fixture(0xBD34)},
                82,
                5,
                active,
                cv,
                db,
                previous={0xDA70: False, 0xF9F: True},
            )
        )
    for active in (False, True):
        for old in (False, True):
            src = {
                i: fixture(k)
                for i, k in enumerate(
                    (0x5FF7, 0x2E00, 0x62C4, 0x6D36, 0x699A, 0xBD34, 0xA688, 0x9153)
                )
            }
            controls.append(
                run_case(
                    vm,
                    src,
                    active=active,
                    previous={0xD247: old, 0xF9F: not old, 0x10DE: False, 0x47C2: True},
                )
            )
    check(
        len(basic) == 384 and len(duplicates) == 130 and len(caps) == 130 and len(controls) == 27,
        "case count",
    )
    check(
        sum(bool(r[-1]) for r in basic) == 285 and all(len(r[-1]) == 1 for r in duplicates),
        "availability",
    )
    print("PASS", len(basic), len(duplicates), len(caps), len(controls), flush=True)
    write(
        "prepared-rebuild.json",
        dict(
            scope="Original 71F290 from a synthetic owned core list, selected slot indices and acquired item identities. Physical magic, subtype flag, conversion and doubling are explicit controls. Prior rows may set a preserved flag. No spell activation, future refill, legality or paper shortcut inferred.",
            columns="stage magic convert_yin double_yang donors prepared".split(),
            donors="slot item subtype output quantity rank admitted".split(),
            prepared="index item quantity flags serial".split(),
            basic=basic,
            duplicates=duplicates,
            caps=caps,
            controls=controls,
        ),
    )
    write("prepared-rebuild-native.json", vm.receipt())


if __name__ == "__main__":
    main()
