"""Test the two current player maps and resolve actual amounts from serialized rows."""

from lab import check, digest, p32, u32, write
from machine import HANDLE, PLAYER, STACK, Lab, q
from progress_bonus import bind, choose
from snapshot_more import verify
from snapshot_wire import ARRAY, CURSOR, LIMIT, OUTPUT, prepare, split
from status_factory import permit, pointer

BASE = 0x4F100000
SPECS = (
    (
        0x5DA0,
        0x11395FA,
        0x1139914,
        (0x72C21DAB, 10, 12, [(0x78FCDEB9, 0, 4), (0x81118CBF, 4, 4), (0x8A2F4CB7, 8, 4)]),
    ),
    (
        0x5DF0,
        0x1139A0A,
        0x1139B99,
        (0x8D0FAF11, 120, 12, [(0xC7119443, 0, 4), (0xA64C0D7D, 4, 4), (0x32FA6E85, 8, 4)]),
    ),
)


def setup(vm):
    prepare(vm)
    bind(vm)
    vm.buffer(BASE, 0x80000)
    vm.put(HANDLE + 8, q(HANDLE + 0x300))
    vm.put(HANDLE + 0x328, b"\1")
    for _, a, b, spec in SPECS:
        vm.allow(a, b, "player progress rows")
    for fn in (0xAA5F0C, 0xA61894, 0x703D54, 0xA53208, 0xA531E8, 0x703B0C, 0x703DC8):
        permit(vm, fn)


def buckets(vm, index, entries, *, offset=None):
    base = PLAYER + (SPECS[index][0] if offset is None else offset)
    start = BASE + index * 0x30000
    root = start + 0x20000
    vm.put(start, q(root) * 16384)
    vm.put(base + 8, q(root) + q(len(entries)) + q(start) + q(root) * 2 + q(8191) + q(8192))
    vm.put(root, q(root + (64 if entries else 0)) + q(root + 64 * len(entries)))
    for j, (k, x, y) in enumerate(entries):
        block = root + 64 * (j + 1)
        vm.put(
            block,
            q(block + 64 if j + 1 < len(entries) else root)
            + q(block - 64)
            + p32(k)
            + p32(x)
            + p32(y),
        )
        h = 0xCBF29CE484222325
        for b in p32(k):
            h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
        slot = start + 16 * (h & 8191)
        check(pointer(vm, slot) == root, "fixture collision")
        vm.put(slot, q(block) * 2)


def encode(vm, index, entries):
    off, a, b, spec = SPECS[index]
    tag, n, stride, _ = spec
    buckets(vm, index, entries)
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + LIMIT))
    vm.put(OUTPUT - 32, b"\x87" * (LIMIT + 64))
    vm.put(ARRAY - 32, b"\x91" * (n * stride + 64))
    vm.run(a, b, rsi=CURSOR, r14=HANDLE, r13=ARRAY, rbx=0, rbp=STACK + 0x119, limit=300000)
    length = pointer(vm, CURSOR) - OUTPUT
    raw = vm.peek(OUTPUT, length)
    check(
        length == 12 + 36 * n
        and vm.peek(OUTPUT - 32, 32) == vm.peek(OUTPUT + length, 32) == b"\x87" * 32,
        "bounded output",
    )
    check(
        vm.peek(ARRAY - 32, 32) == vm.peek(ARRAY + n * stride, 32) == b"\x91" * 32,
        "bounded projection",
    )
    projected = b"".join(p32(v) for item in entries[:n] for v in item).ljust(n * stride, b"\0")
    check(vm.peek(ARRAY, n * stride) == projected, "projection")
    fields = split(raw)
    check(list(fields) == [tag], "one map")
    verify(fields, projected, spec)
    return [index, len(entries), length, digest(raw)], fields[tag]


def main():
    vm = Lab()
    setup(vm)
    rows = []
    for i, spec in enumerate(SPECS):
        count = spec[3][1]
        for n in (0, 3, count, count + 1, 3):
            rows.append(encode(vm, i, [(302 + j, 110 + j, 11 + j) for j in range(n)])[0])
        print(i, rows[-1], flush=True)
    checks = []
    for capped, progress in ((3, 0), (6, 2000), (9, 5000)):
        choose(vm, 0xD60F, 0, progress)
        for amount in (0, 9, 10, 40, 89, 90, 329, 330, 799, 800):
            gifts = list(vm.gifts.items())
            for reverse in (False, True):
                entries = [
                    (u32(b, 8), 1000 + j if reverse else 0, amount)
                    for j, (_, b) in enumerate(gifts)
                ]
                if reverse:
                    entries.reverse()
                signature, body = encode(vm, 0, entries)
                decoded = {}
                for j in range(len(entries)):
                    item = split(body[4 + j * 36 : 4 + (j + 1) * 36])
                    decoded[u32(item[0x78FCDEB9])] = u32(item[0x8A2F4CB7])
                observed = []
                for group, b in gifts:
                    key = u32(b, 8)
                    x = vm.run(0x24017C8, rcx=HANDLE, rdx=key)
                    n = vm.run(0x1E4962C, rcx=key)
                    expected = min(
                        capped, sum(c <= amount for c in (10, 40, 90, 150, 230, 330, 460, 620, 800))
                    )
                    actual = vm.run(0x3F1378, rcx=group)
                    check(
                        x == decoded[key] == amount
                        and n == expected
                        and actual == u32(b, 32 + 8 * n),
                        ("reward", key, x, n, expected, actual),
                    )
                    observed.append([hex(group), key, x, n, actual])
                checks.append([progress, amount, reverse, signature, observed])
    write(
        "snapshot-region.json",
        dict(
            scope="Paired player map writer and live amount reader in a synthetic map. The second player map is checked for structure only. Fixed regional progression supplied to the game reader.",
            maps=SPECS,
            rows=rows,
            rewards=checks,
        ),
    )
    write("snapshot-region-native.json", vm.receipt())
    print("PASS", len(rows), len(checks))


if __name__ == "__main__":
    main()
