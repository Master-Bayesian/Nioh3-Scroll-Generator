"""Verify both current world selectors with the original map conversion and nested writers."""

from lab import check, digest, p16, p32, u32, write
from machine import STACK, Lab, q
from snapshot_more import verify
from snapshot_region import BASE
from snapshot_wire import ARRAY, CURSOR, LIMIT, OUTPUT, prepare, split
from status_factory import permit, pointer

SPECS = (
    (0x388, 0x112E7AD, 0x112E865, 0x783EBE3F, 8, 40, 69),
    (0x3C8, 0x112E8B7, 0x112E976, 0x42FF28A9, 64, 16, 46),
)
COUNT = (
    0x42FF28A9,
    64,
    16,
    [(0x4939E9B7, 0, 4), (0xAC7534D2, 4, 4), (0x76C4A15C, 8, 4), (0x3E67BFD5, 12, 2)],
)
LANES = (0x30570C71, 0x95F9FC76, 0xD2075B93)
ROOT = BASE + 0x1000


def setup(vm):
    prepare(vm)
    vm.buffer(BASE, 0x80000)
    vm.put(BASE, q(BASE + 0x100) + q(BASE + 0x200))
    vm.put(BASE + 0x128, b"\1")
    vm.put(BASE + 0x210, q(ROOT))
    for _, a, b, *_ in SPECS:
        vm.allow(a, b, "world progression map writer")
    for r in (
        0xAAEB00,
        0xA7B508,
        0xAEEC30,
        0xAEEB8C,
        0x7053BC,
        0x705418,
        0x7053A4,
        0xA94074,
        0xA9F178,
        0xACE05C,
        0xA64D20,
        0xA64D78,
        0xA64D98,
        0x703B0C,
        0xA910BC,
        0xA940F0,
        0xA9F1F8,
        0xAEEC18,
        0xAEECBC,
        0x703DC8,
    ):
        permit(vm, r)


def encode(vm, i, n):
    off, a, b, tag, count, width, step = SPECS[i]
    head = BASE + 0x4000 + i * 0x4000
    vm.put(ROOT + off + 8, q(head) + q(n))
    vm.put(head, q(head + (64 if n else 0)) + q(head + n * 64))
    rows = []
    for j in range(n):
        address = head + (j + 1) * 64
        if not i:
            record = (
                p32(j + 1)
                + b"".join(p32(100 * j + t + 120900) for t in range(6))
                + b"".join(p16(110 * j + t + 1800) for t in range(6))
            )
        else:
            record = p32(300 + j) + p32(800 + j) + p32(2400 + j) + p16(500 + j) + bytes(2)
        vm.put(address, q(address + 64 if j + 1 < n else head) + q(address - 64) + record)
        rows.append(record)
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + LIMIT))
    vm.put(OUTPUT - 32, b"\x87" * (LIMIT + 64))
    vm.put(ARRAY - 32, b"\x91" * (count * width + 64))
    vm.put(ARRAY, bytes(width * count))
    vm.run(a, b, rdi=CURSOR, r13=BASE, rbp=STACK + 0x120, frame={0x38: q(ARRAY)}, limit=300000)
    length = pointer(vm, CURSOR) - OUTPUT
    check(
        length == 12 + count * step
        and vm.peek(OUTPUT - 32, 32) == vm.peek(OUTPUT + length, 32) == b"\x87" * 32,
        ("width", length),
    )
    check(
        vm.peek(ARRAY - 32, 32) == vm.peek(ARRAY + width * count, 32) == b"\x91" * 32,
        "projection bounds",
    )
    expected = b"".join(rows[:count]).ljust(count * width, b"\0")
    check(vm.peek(ARRAY, width * count) == expected, "list conversion")
    raw = vm.peek(OUTPUT, length)
    tags = split(raw)
    check(list(tags) == [tag] and u32(tags[tag]) == count, "outer header")
    if i:
        verify(tags, expected, COUNT)
    else:
        for j in range(8):
            z = 4 + j * step
            fields = split(tags[tag][z : z + step])
            t = expected[40 * j : 40 * j + 40]
            check(
                tuple(fields) == LANES
                and list(fields.values()) == [t[:1], p32(6) + t[4:28], p32(6) + t[28:]],
                "lane mapping",
            )
    return [i, n, length, digest(raw)]


def main():
    vm = Lab()
    setup(vm)
    rows = []
    for i, (_, a, b, tag, count, width, step) in enumerate(SPECS):
        tests = [encode(vm, i, n) for n in (0, 3, count, count + 1, 3)]
        check(tests[1] == tests[-1] and tests[2][-1] == tests[3][-1], "repeat and saturation")
        rows.extend(tests)
    write(
        "snapshot-area.json",
        dict(
            scope="Selected world maps. Fixed number of framed rows, explicit nested lengths. Typed conversion only, no reward activation inferred.",
            fields=SPECS,
            count=COUNT,
            lanes=LANES,
            rows=rows,
        ),
    )
    write("snapshot-area-native.json", vm.receipt())
    print("PASS", len(rows), rows[1], rows[-1])


if __name__ == "__main__":
    main()
