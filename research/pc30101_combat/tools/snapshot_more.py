"""Independent bounded writers for auxiliary combat inputs and two separate parent objects."""

import struct

from lab import check, digest, p32, u32, write
from machine import HANDLE, NODE, PLAYER, STACK, STORE, Lab, q
from snapshot_wire import ARRAY, CURSOR, OUTPUT, prepare, split
from status_factory import permit, pointer

DEEP = 0x45000000
WIDE = 0x6000
ROOT = NODE + 0x400
FIELDS = (
    (0x1139F8A, 0x113A026),
    (0x113A5B8, 0x113A5E1),
    (0x113A712, 0x113A796),
    (0x113ABEF, 0x113AC48),
    (0x11298D1, 0x1129985),
    (0x112BB1D, 0x112BB55),
)
NEST = [
    (
        0x5B7B8239,
        200,
        16,
        [(0x36B39CC7, 0, 2), (0x53310FC2, 4, 1), (0xA4AF439B, 8, 4), (0x27D63D4F, 12, 4)],
    ),
    (
        0x32AF52F6,
        4,
        16,
        [(0xBA6279E7, 0, 2), (0x9FBCCAB5, 4, 4), (0x15C9A99D, 8, 4), (0x512062D6, 12, 4)],
    ),
    (0xE6DE8251, 27, 8, [(0x601F2285, 0, 8)]),
]
SIMPLE = [
    (0x7E4E8121, 0x6350, 4),
    (0xE8E86AAE, 0x6354, 1),
    (0xF39D4F09, 0x23B62C, 4),
    (0x6DF759E5, 0x2461B4, 4),
    (0x2EC1E76C, 0x2461B8, 4),
]


def setup(vm):
    prepare(vm)
    for rva in (
        0xAED528,
        0xAED0BC,
        0xAECCE8,
        0xAED5B4,
        0xAED144,
        0xAECD74,
        0xA4243C,
        0x703B0C,
        0xA6B3E0,
        0x7059B0,
        0xA758D4,
        0xA55C24,
        0xAE1E20,
        0xA67D34,
        0xAAD8E0,
        0xA55C94,
        0xAE2920,
        0xA65404,
        0xA424B4,
        0xA42494,
        0x703DC8,
        0x704084,
        0x705A04,
        0xA75928,
        0xA55D08,
        0xA55C7C,
        0x703EC4,
        0xA67DB0,
        0xA55CE8,
        0xAE2998,
        0xAE2978,
    ):
        permit(vm, rva)
    for a, b in FIELDS:
        vm.allow(a, b, "selected nested combat writer")
    vm.put(ROOT, q(ROOT + 0x80))
    vm.put(ROOT + 0x90, q(DEEP))
    vm.buffer(DEEP + 0x23B000, 0xC000)


def inputs(vm, n, variant):
    head = STORE + 0x400
    vm.put(PLAYER + 0x5F20, q(head))
    vm.put(head, q(head + 64 if n else head) + q(head + 64 * n))
    vm.put(ARRAY, bytes(3200))
    slots = []
    for i in range(n):
        addr = head + 64 * (i + 1)
        row = struct.pack("<H2xIII", 1000 + variant + i, 30 + variant + i, 41 + i, 54321 + i)
        vm.put(addr, q(addr + 64 if i + 1 < n else head) + q(addr - 64) + row)
        slots.append(row)
    for j, (tag, off, width) in enumerate(SIMPLE):
        vm.put((PLAYER if j < 2 else DEEP) + off, p32(variant + 1 + 332 * j)[:width])
    for off, count in ((0x63B0, 64), (0x6110, 216)):
        vm.put(PLAYER + off, bytes((57 + variant + i * 7) % 256 for i in range(count)))
    return b"".join(slots[:200]).ljust(3200, b"\0")


def verify(rows, src, spec):
    k, n, stride, parts = spec
    raw = rows[k]
    span = sum(8 + s for tag, o, s in parts) + (4 if k == 0xE6DE8251 else 0)
    check(
        u32(raw) == n and len(raw) == 4 + n * span,
        ("count and width", hex(k), len(raw), span, n, u32(raw)),
    )
    for i in range(n):
        body = split(raw[4 + i * span : 4 + (i + 1) * span])
        check(list(body) == [t for t, o, s in parts], "nested order")
        for t, o, s in parts:
            expected = src[stride * i + o : stride * i + o + s]
            if k == 0xE6DE8251:
                expected = p32(4) + expected
            check(body[t] == expected, ("row", hex(k), i, hex(t)))


def case(vm, n, variant):
    converted = inputs(vm, n, variant)
    vm.put(OUTPUT - 32, b"\xbc" * (WIDE + 64))
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + WIDE))
    blocks = []
    for i, (a, b) in enumerate(FIELDS):
        pos = pointer(vm, CURSOR)
        args = dict(rsi=CURSOR, r14=HANDLE, rbx=0, rbp=STACK + 0x119, r12=ARRAY)
        if i >= 4:
            args.update(r12=ROOT, rdi=CURSOR, rdx=OUTPUT + WIDE, r8=pos)
        vm.run(a, b, limit=250000, **args)
        end = pointer(vm, CURSOR)
        check(pos < end < OUTPUT + WIDE, "cursor")
        blocks.append(vm.peek(pos, end - pos))
    check(
        vm.peek(OUTPUT - 32, 32) == vm.peek(OUTPUT + WIDE, 32) == b"\xbc" * 32, "writer red zones"
    )
    check(vm.peek(ARRAY, 3200) == converted, "first 200 converted rows")
    rows = split(b"".join(blocks))
    check(len(rows) == len(SIMPLE) + len(NEST), "distinct tags")
    for j, (tag, off, width) in enumerate(SIMPLE):
        check(rows[tag] == vm.peek((PLAYER if j < 2 else DEEP) + off, width), ("direct", hex(tag)))
    for spec, data in zip(
        NEST, [converted, vm.peek(PLAYER + 0x63B0, 64), vm.peek(PLAYER + 0x6110, 216)]
    ):
        verify(rows, data, spec)
    return dict(
        n=n,
        variant=variant,
        sizes=[[hex(k), len(v)] for k, v in rows.items()],
        hashes=list(map(digest, blocks)),
    )


def main():
    vm = Lab()
    setup(vm)
    allrows = []
    for n, v in ((0, 0), (3, 7), (200, 5), (201, 1), (3, 7)):
        report = case(vm, n, v)
        print(n, v, report["sizes"], flush=True)
        allrows.append(report)
    check(allrows[1] == allrows[-1], "repeat")
    write(
        "snapshot-more.json",
        dict(
            scope="Selected original writer blocks. Synthetic linked input and secondary object only. The 201-row conversion clip is not permission to discard excess save rows.",
            ranges=[[hex(a), hex(b)] for a, b in FIELDS],
            simple=[[hex(k), hex(o), n] for k, o, n in SIMPLE],
            nested=[
                [hex(k), n, s, [[hex(t), o, w] for t, o, w in parts]] for k, n, s, parts in NEST
            ],
            cases=allrows[:-1],
        ),
    )
    write("snapshot-more-native.json", vm.receipt())


if __name__ == "__main__":
    main()
