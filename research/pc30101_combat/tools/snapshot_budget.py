"""Connect bounded skill-budget and secondary flag writers to indexed, native reads."""

from lab import check, digest, p16, p32, write
from machine import HANDLE, PLAYER, STACK, Lab, q
from snapshot_more import verify
from snapshot_wire import ARRAY, CURSOR, LIMIT, OUTPUT, prepare, split
from status_factory import permit, pointer

BASE = 0x4F100000
SPECS = [
    (
        0x6010,
        0x113A229,
        0x113A2BA,
        (0x083C1325, 10, 12, [(0xC95973D7, 0, 4), (0x43720F86, 4, 4), (0xF45A73BD, 8, 4)]),
    ),
    (
        0x6050,
        0x113A30E,
        0x113A39A,
        (0xADBC4181, 300, 4, [(0x104AF70F, 0, 2), (0x3EC2E54D, 2, 1), (0x041445F4, 3, 1)]),
    ),
]
INPUTS = ((0, 0), (4, 13), (10, 300), (11, 301), (4, 13))


def setup(vm):
    prepare(vm)
    for k in (
        0xAAFAF8,
        0xAED344,
        0xA8CA18,
        0xAC91E8,
        0xAED3CC,
        0xA8CA8C,
        0xA8CA6C,
        0x703B0C,
        0x703DC8,
        0xA54D24,
        0xAED2A0,
        0xAED32C,
        0x7031BC,
        0x703210,
        0x703EC4,
        0x705274,
        0x1E3724,
        0x1E3690,
        0x31A3E8,
        0x31BD74,
        0x1E35B4,
        0x1E35F4,
        0x31BE60,
        0x82BE68,
    ):
        permit(vm, k)
    for _, a, b, _ in SPECS:
        vm.allow(a, b, "current bounded map writer")
    vm.buffer(BASE, 0x60000)


def place(vm, i, rows):
    start = BASE + 0x30000 * i
    off, _, _, (_, n, stride, parts) = SPECS[i]
    base = PLAYER + off
    head = start + 0x20000
    width = parts[0][2]
    mask = 8191
    vm.put(start, q(head) * (2 * (mask + 1)))
    vm.put(
        base + 8, q(head) + q(len(rows)) + q(start) + q(start + 0x20000) * 2 + q(mask) + q(mask + 1)
    )
    vm.put(head, q(head + 64 if rows else head) + q(head + 64 * len(rows)))
    by_key = {}
    buckets = set()
    for j, row in enumerate(rows):
        p = head + 64 * (j + 1)
        check(len(row) == stride, "node")
        vm.put(p, q(p + 64 if j + 1 < len(rows) else head) + q(p - 64) + row)
        h = 0xCBF29CE484222325
        key = int.from_bytes(row[:width], "little")
        for b in row[:width]:
            h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
        bucket = start + 16 * (h & mask)
        check(bucket not in buckets, ("fixture bucket overlap", i, j))
        buckets.add(bucket)
        vm.put(bucket, q(p) * 2)
        by_key[key] = p
    return by_key


def read(vm, i, key):
    a, b = ((0x1E35B4, 0x1E35F4), (0x31BE60, 0x82BE68))[i]
    mask = 255 if i else 0xFFFFFFFF
    return [vm.run(r, rcx=HANDLE, rdx=key) & mask for r in (a, b)]


def case(vm, i, n):
    off, a, b, spec = SPECS[i]
    tag, cap, stride, _ = spec
    key = 0x200 if i else 0x10012
    rows = [
        (
            p16(key + j) + bytes([j % 2, j // 2 % 2])
            if i
            else p32(key + j) + p32(400 + j) + p32(j * 4 + 8)
        )
        for j in range(n)
    ]
    place(vm, i, rows)
    for j in range(n):
        check(
            read(vm, i, key + j) == ([j % 2, j // 2 % 2] if i else [400 + j, j * 4 + 8]),
            ("lookup", i, j),
        )
    check(read(vm, i, key + n) == [0, 0], "absent")
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + LIMIT))
    vm.put(OUTPUT - 32, b"\x88" * (LIMIT + 64))
    size = stride * cap
    vm.put(ARRAY - 32, b"\x92" * (size + 64))
    vm.run(a, b, rsi=CURSOR, r14=HANDLE, rbx=0, rbp=STACK + 0x119, r12=ARRAY, limit=300000)
    width = pointer(vm, CURSOR) - OUTPUT
    check(
        0 < width <= LIMIT
        and vm.peek(OUTPUT - 32, 32) == vm.peek(OUTPUT + width, 32) == b"\x88" * 32,
        "bounded output",
    )
    check(
        vm.peek(ARRAY - 32, 32) == vm.peek(ARRAY + size, 32) == b"\x92" * 32, "bounded projection"
    )
    raw = vm.peek(OUTPUT, width)
    expected = b"".join(rows[:cap]).ljust(size, b"\0")
    check(expected == vm.peek(ARRAY, size), "ordered projection")
    mapped = split(raw)
    check(list(mapped) == [tag], "one field")
    verify(mapped, expected, spec)
    return [n, width, digest(raw)]


def main():
    vm = Lab()
    setup(vm)
    data = []
    for ns in INPUTS:
        row = [case(vm, i, n) for i, n in enumerate(ns)]
        print(ns, [r[1] for r in row], flush=True)
        data.append(row)
    check(data[1] == data[-1], "repeat")
    write(
        "snapshot-budget.json",
        dict(
            scope="Original field writes and keyed reads on synthetic lists. Ordered prefixes; missing entries yield zero. Distinct skill ranks and title fields are outside this pair.",
            tables=[
                [hex(o), hex(t), n, w, [[hex(k), p, s] for k, p, s in fields]]
                for o, a, b, (t, n, w, fields) in SPECS
            ],
            rows=data,
        ),
    )
    write("snapshot-budget-native.json", vm.receipt())


if __name__ == "__main__":
    main()
