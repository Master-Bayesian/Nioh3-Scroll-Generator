"""Exercise the counted skill writer including the nonzero defaults of unused rows."""

import struct

from lab import check, digest, u32, write
from machine import HANDLE, PLAYER, STACK, Lab, q
from snapshot_wire import CURSOR, prepare, split
from status_factory import permit, pointer

LINKS = 0x47000000
PACKED = LINKS + 0x30000
OUT = PACKED + 0x10000
FIELDS = (
    (0xE6A3A9B0, 0, 2),
    (0xCC03F7B1, 8, 1),
    (0x5E296F9C, 9, 1),
    (0xC573E184, 10, 2),
    (0x5EA83962, 12, 2),
    (0x0474B37D, 16, 8),
)
DEFAULT = bytes(8) + bytes.fromhex("00010100") + bytes(12)
COUNT = 2000
WIDTH = 12 + 64 * COUNT


def setup(vm):
    prepare(vm)
    for rva in (
        0x99F3C0,
        0x9A642C,
        0xADD79C,
        0xADD820,
        0x7031BC,
        0x703EC4,
        0x703210,
        0x702E54,
        0x702F48,
        0x702EA8,
        0x702B84,
    ):
        permit(vm, rva)
    vm.allow(0x113A3EE, 0x113A4DD, "active skill record and default writer")
    vm.buffer(LINKS, 0x61000)


def row(i):
    return struct.pack(
        "<H6xBBHH2xQ",
        0x8781 if not i else i,
        (i + 2) % 7,
        (i + 3) % 5,
        1 + i,
        i % 2 ^ 1,
        0xABC0000000000000 + i,
    )


def case(vm, n):
    vm.put(PLAYER + 0x6098, q(LINKS))
    vm.put(LINKS, q(LINKS + 64 if n else LINKS) + q(LINKS + 64 * n))
    source = []
    for i in range(n):
        p = LINKS + 64 * (i + 1)
        b = row(i)
        vm.put(p, q(p + 64 if i + 1 < n else LINKS) + q(p - 64) + b)
        source.append(b)
    vm.put(PACKED, bytes(COUNT * 24))
    vm.put(OUT - 16, b"\xbc" * (WIDTH + 64))
    vm.put(CURSOR, q(OUT) + q(OUT + WIDTH + 32))
    vm.run(
        0x113A3EE, 0x113A4DD, r14=HANDLE, rbp=STACK + 0x119, rsi=CURSOR, r12=PACKED, limit=3000000
    )
    check(pointer(vm, CURSOR) == OUT + WIDTH, "end")
    check(vm.peek(OUT - 16, 16) == vm.peek(OUT + WIDTH, 16) == b"\xbc" * 16, "bounds")
    received = split(vm.peek(OUT, WIDTH))
    check(list(received) == [0x9BB231A2], "parent tag")
    raw = received[0x9BB231A2]
    check(u32(raw) == COUNT, "population")
    expected = source[:COUNT] + [DEFAULT] * max(0, COUNT - n)
    check(
        vm.peek(PACKED, COUNT * 24) == b"".join(expected),
        ("conversion", n, vm.peek(PACKED + 24 * (COUNT - 1), 24).hex()),
    )
    for i, b in enumerate(expected):
        a = 4 + i * 64
        fields = split(raw[a : a + 64])
        check(list(fields) == [t for t, o, w in FIELDS], "order")
        check(all(fields[t] == b[o : o + w] for t, o, w in FIELDS), "skill mismatch")
    return [n, digest(raw), min(COUNT, n), max(0, COUNT - n)]


def main():
    vm = Lab()
    setup(vm)
    rows = []
    for n in (0, 2, 2000, 2001, 2):
        r = case(vm, n)
        print(r, flush=True)
        rows.append(r)
    check(rows[1] == rows[-1], "repeat")
    write(
        "snapshot-skills.json",
        dict(
            scope="Native writer only. Link enumeration, clipping and default tail on synthetic records. No entitlement conclusion.",
            tag="0x9bb231a2",
            fields=[[hex(k), o, w] for k, o, w in FIELDS],
            entry_bytes=64,
            unused=[int.from_bytes(DEFAULT[o : o + w], "little") for k, o, w in FIELDS],
            columns="input_nodes payload_sha256 copied defaults".split(),
            rows=rows[:-1],
        ),
    )
    write("snapshot-skills-native.json", vm.receipt())


if __name__ == "__main__":
    main()
