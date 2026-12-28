"""Title rank map, wire fields and contributions on the PC 3.01.01 collector."""

from groups import clear, entries, group_rows, model
from lab import check, digest, p16, p32, u16, u32, write
from machine import HANDLE, MANAGER, PLAYER, STACK, STORE, Lab, q
from snapshot_more import FIELDS, NEST, WIDE, verify
from snapshot_more import setup as nested
from snapshot_region import BASE
from snapshot_wire import ARRAY, CURSOR, OUTPUT, split
from status_factory import permit, pointer


def setup(vm):
    nested(vm)
    vm.buffer(BASE, 0x80000)
    vm.groups = group_rows(vm.ar)
    vm.titles = {u16(r, 128): r for r in vm.ar.rows(782, 272, 36)}
    check(
        0 not in vm.titles
        and len(vm.titles) == 36
        and all(u16(x, 136) in vm.groups for x in vm.titles.values()),
        "title identifiers",
    )
    vm.resource(0x39C00000, 0x7E0, vm.ar[782], 272, 128, 2, 151)
    vm.allow(0x3193AD, 0x31941E, "all title bonuses")
    vm.allow(0x1C4A38E, 0x1C4A4CF, "title rank switch")
    for a in (0x3F1804, 0x3F1910, 0x3F1A2C, 0x3F19AC, 0xA41454):
        permit(vm, a)
    return vm


def assign(vm, rows):
    table = PLAYER + 0x5F18
    root = BASE + 0x20000
    vm.put(BASE, q(root) * 16384)
    vm.put(table + 8, q(root) + q(len(rows)) + q(BASE) + q(root) * 2 + q(8191) + q(8192))
    vm.put(root, q(root + (64 if rows else 0)) + q(root + 64 * len(rows)))
    raw = bytearray()
    for j, (key, selection, rank, other) in enumerate(rows):
        part = p16(key) + p16(0) + p32(selection) + p32(rank) + p32(other)
        raw += part
        node = root + (j + 1) * 64
        vm.put(node, q(node + 64 if j + 1 < len(rows) else root) + q(node - 64) + part)
        h = 0xCBF29CE484222325
        for x in p16(key):
            h = ((h ^ x) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
        slot = BASE + 16 * (h & 8191)
        check(pointer(vm, slot) == root, "title fixture collision")
        vm.put(slot, q(node) * 2)
    vm.put(ARRAY, bytes(3200))
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + WIDE))
    vm.run(*FIELDS[0], rsi=CURSOR, r14=HANDLE, rbx=0, rbp=STACK + 0x119, r12=ARRAY, limit=250000)
    data = vm.peek(OUTPUT, pointer(vm, CURSOR) - OUTPUT)
    verify(split(data), raw.ljust(3200, b"\0"), NEST[0])
    return digest(data)


def probe(vm, style, rows):
    stamp = assign(vm, rows)
    expected = []
    ranks = {k: n for k, _, n, _ in rows}
    for key, b in vm.titles.items():
        rank = ranks.get(key, 0)
        check(vm.run(0x3F1910, rcx=HANDLE, rdx=key) == rank, "map lookup")
        if rank:
            expected.append((u16(b, 136), u32(b, 4 + 4 * rank) if 0 <= rank <= 30 else 0))
    clear(vm)
    vm.run(
        0x3193AD, 0x31941E, rbx=MANAGER, rdi=0, rsi=STORE, frame={0x30: p32(style)}, limit=300000
    )
    actual = entries(vm, style)
    check(
        actual == model(vm.groups, expected) and not entries(vm, 1 - style),
        ("title collector", style, actual, expected),
    )
    return [style, rows, actual, stamp]


def main():
    vm = setup(Lab())
    data = [(k, 1, u32(b, 140), 555) for k, b in vm.titles.items()]
    catalog = []
    for k, b in vm.titles.items():
        n = u32(b, 140)
        levels = [u32(b, 4 + 4 * i) for i in range(31)]
        check(
            n in (5, 9) and all(levels[1 : n + 1]) and not any(levels[10:]),
            ("filled ranks", hex(k), n, levels),
        )
        catalog.append([k, u16(b, 132), u16(b, 136), n, levels])
    trials = []
    for rank in range(32):
        trials.append(
            probe(vm, rank % 2, [(k, j % 4, rank, 900 + j) for j, k in enumerate(vm.titles)])
        )
    singles = [probe(vm, j % 2, [(k, j % 4, rank, 11)]) for j, (k, _, rank, _) in enumerate(data)]
    controls = []
    for i in range(2):
        controls.extend(
            [
                probe(vm, i, x)
                for x in (
                    [],
                    data,
                    [(k, 6, r, 0) for k, _, r, _ in data[::-1]],
                    [(k, 1, 0, 555) for k, _, _, _ in data],
                )
            ]
        )
        a, b, c, d = controls[-4:]
        check(
            not a[2] and not d[2] and b[2] == c[2] and len(b[2]) == 36 and b[3] != c[3],
            "independent fields",
        )
    check(len({r[1] for r in catalog}) == 9 and sum(r[3] for r in catalog) == 308, "catalog")
    write(
        "title-source.json",
        dict(
            scope="Direct synthetic map, original nested writer, original rank lookups, group collection in both styles. Combined rows test dispatch, not purchase feasibility. Ranks above +8C are negative controls.",
            catalog=catalog,
            trials=trials,
            singles=singles,
            controls=controls,
            tag=NEST[0],
            fields="id category group parameter_8c rank_values_including_zero",
            schema="style [id byte rank other] groups wireSHA256",
        ),
    )
    write("title-source-native.json", vm.receipt())
    print([(hex(k), n, v[:10]) for k, c, g, n, v in catalog if v[0] or n == 5])
    print("PASS", len(trials), len(singles), len(controls), sum(r[3] for r in catalog))


if __name__ == "__main__":
    main()
