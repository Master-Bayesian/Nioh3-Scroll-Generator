"""Check player-to-field bindings using paired instructions and the native bounded TLV writer."""

import struct

from lab import check, digest, p32, u32, write
from machine import HANDLE, NODE, PLAYER, SCRATCH, STACK, STORE, Lab, q
from status_factory import permit, pointer

CURSOR = NODE
STAGE = NODE + 0x180
OUTPUT = SCRATCH + 0x6000
ARRAY = STORE + 0x8000
STRIDE = 0x43
LIMIT = 0x3000
PROGRAMS = (
    (0x1138538, 0x113869C),
    (0x113876B, 0x113886E),
    (0x1138942, 0x1138E59),
    (0x1138E78, 0x1138E8F),
    (0x1139D2B, 0x1139D9E),
    (0x113B1D7, 0x113B1EE),
    (0x1135DA9, 0x1135DBD),
)
SLOTS = (
    (0x9EC71EC4, 4, 0),
    (0x31F58C89, 8, 8),
    (0x7E167570, 4, 16),
    (0xB412C027, 1, 20),
    (0xD8BD6F8C, 1, 21),
    (0x99641529, 1, 22),
)
PLAYER_TAGS = (
    (0x607E11FF, 0x94, 28),
    (0x614D187E, 0xB0, 28),
    (0xAD211F91, 0xCC, 8),
    (0x7C53B0C6, 0xD4, 4),
    (0x360E2D48, 0xD8, 1),
    (0x3520992B, 0x100, 8),
    (0x618D6712, 0x108, 0xC00),
    (0x2441B18A, 0x148, 2),
    (0x29C05501, 0x5E80, 4),
    (0xF454D443, 0x5E84, 4),
    (0xD21F2944, 0x5E88, 4),
    (0x5A3AADF8, 0x5E8C, 4),
    (0xCADD9D3B, 0x5E90, 4),
    (0x5F81D21B, 0x6A60, 4),
)
OTHER = ((0xA6C2D359, 0x45, 1),)


def prepare(vm):
    vm.permitted = set()
    for rva in (
        0x701D9C,
        0xA4E760,
        0x703B60,
        0x7032D4,
        0x7022C4,
        0xAA6018,
        0xA67DC8,
        0x703D78,
        0x703D20,
        0x702274,
        0x701978,
        0xA4E7D4,
        0xA4E7B4,
        0x703C4C,
        0x703BB4,
        0x703DE8,
        0x703328,
        0x702318,
        0xAA608C,
        0xAA606C,
    ):
        permit(vm, rva)
    for a, b in PROGRAMS:
        vm.allow(a, b, "original selected field writer")
    vm.put(NODE + 0x100, q(STAGE))


def split(data):
    at = 0
    rows = {}
    while at < len(data):
        check(at + 8 <= len(data), "short header")
        k, n = struct.unpack_from("<II", data, at)
        check(k not in rows and at + 8 + n <= len(data), "ambiguous or truncated field")
        rows[k] = data[at + 8 : at + 8 + n]
        at += 8 + n
    return rows


def fill(vm, n):
    check(n in (0, 1, 3, 128), "defined matrix")
    head = STORE + 0x400
    vm.put(PLAYER + 0x110, q(head))
    vm.put(head, q(head + 64 if n else head) + q(head + 64 * n))
    rows = []
    for i in range(n):
        k = (3, 465, 240)[i] if i < 3 else 1000 + i
        level = (50, 25, 1)[i] if i < 3 else i + 1
        v = struct.pack(
            "<I4xQIBBBx", k, 0x1234567800000000 + i, level, (i + 1) % 2, (i + 2) % 5, i + 3
        )
        pos = head + 64 * (i + 1)
        vm.put(pos, q(pos + 64 if i < n - 1 else head) + q(pos - 64) + v)
        rows.append(v)
    vm.put(ARRAY, bytes(0xC00))
    vm.put(STORE + 0x7000, bytes(24))
    vm.run(0xA67DC8, rcx=ARRAY, rdx=PLAYER + 0x108, r8=STORE + 0x7000)
    check(
        vm.peek(ARRAY, 0xC00) == b"".join(rows) + bytes((128 - n) * 24),
        "tree list to packed temporary",
    )
    return rows


def run(vm, n, variant):
    # Keep distinct, nonzero values around narrow fields to test width.
    for base, tags in ((PLAYER, PLAYER_TAGS), (STAGE, OTHER)):
        for i, (k, off, width) in enumerate(tags):
            if off != 0x108:
                vm.put(base + off, bytes((variant + 31 * i + 17 * j) % 256 for j in range(width)))
    vm.put(STAGE + 0x45, bytes([variant]))
    rows = fill(vm, n)
    vm.put(OUTPUT - 32, b"\xbc" * (LIMIT + 64))
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + LIMIT))
    blocks = []
    for j, (a, b) in enumerate(PROGRAMS):
        before = pointer(vm, CURSOR)
        args = dict(rsi=CURSOR, r14=HANDLE, rbx=0, rbp=STACK + 0x119, r13=ARRAY)
        if j == 6:
            args.update(rsi=NODE + 0x100, rdi=CURSOR)
        vm.run(a, b, limit=200000, **args)
        after = pointer(vm, CURSOR)
        check(before < after < OUTPUT + LIMIT, "writer bounds")
        blocks.append(vm.peek(before, after - before))
    check(vm.peek(OUTPUT - 32, 32) == vm.peek(OUTPUT + LIMIT, 32) == b"\xbc" * 32, "red zones")
    by_tag = split(b"".join(blocks[:-1]))
    stage = split(blocks[-1])
    for data, base, tags in ((by_tag, PLAYER, PLAYER_TAGS), (stage, STAGE, OTHER)):
        check(list(data) == [k for k, o, w in tags], ("field order", [hex(q) for q in data]))
        for k, off, width in tags:
            d = data[k]
            if off == 0x108:
                check(len(d) == 4 + 128 * STRIDE and u32(d) == 128, "nested registry")
                for i in range(128):
                    payload = d[4 + i * STRIDE : 4 + (i + 1) * STRIDE]
                    fields = split(payload)
                    expected = rows[i] if i < n else bytes(24)
                    check(list(fields) == [s[0] for s in SLOTS], "nested sequence")
                    for tag, size, offset in SLOTS:
                        check(
                            fields[tag] == expected[offset : offset + size],
                            ("registry", i, hex(tag)),
                        )
            else:
                expected = vm.peek(base + off, width)
                if width > 4:
                    expected = p32(width // 4) + expected
                check(d == expected, ("field", hex(k), hex(off), len(d), len(expected)))
    return dict(
        case=[n, variant],
        sizes=[len(v) for v in by_tag.values()] + [len(stage[0xA6C2D359])],
        blocks=[[hex(a), hex(b), len(v), digest(v)] for (a, b), v in zip(PROGRAMS, blocks)],
        hashes=[digest(b"".join(blocks[:-1])), digest(blocks[-1])],
    )


def main():
    vm = Lab()
    prepare(vm)
    samples = []
    for n, tag in ((0, 0), (1, 1), (3, 4), (128, 5), (3, 4)):
        witness = run(vm, n, tag)
        samples.append(witness)
        print(witness["case"], witness["sizes"], flush=True)
    check(samples[2] == samples[-1], "repeated projection")
    write(
        "snapshot-wire.json",
        dict(
            scope="Isolated native field writers and synthetic registry conversion. Bounded writer-only verification at selected offsets. No user save, protection handling, application readback or game acceptance.",
            fields=[[hex(k), hex(off), width] for k, off, width in PLAYER_TAGS + OTHER],
            nested=[[hex(t), n, o] for t, n, o in SLOTS],
            cases=samples[:-1],
        ),
    )
    write("snapshot-wire-native.json", vm.receipt())


if __name__ == "__main__":
    main()
