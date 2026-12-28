"""Connect profile byte writers to the regional mode, gate and selected difficulty."""

from lab import check, digest, write
from machine import STACK, Lab, q
from region_source import CONTROL, PROFILE, make, run, setup
from snapshot_wire import CURSOR, LIMIT, OUTPUT, split
from status_factory import pointer


def main():
    vm = setup(Lab())
    vm.allow(0x11352C0, 0x1135429, "current and regional mode")
    vm.allow(0x1135D95, 0x1135DBD, "medicine and area selectors")
    make(vm, 1, 1, 800)
    tags = (0x5990F4BA, 0xA0368A08, 0x382D9CE4, 0xA6C2D359)
    rows = []
    for place in range(256):
        difficulty = place % 5 + 1
        value = [place % 6, place, place % 4, difficulty]
        vm.put(PROFILE + 0x10, bytes(value[:2]))
        vm.put(PROFILE + 0x44, bytes(value[2:]))
        vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + LIMIT))
        vm.run(0x11352C0, 0x1135429, rcx=CONTROL + 8, rdx=CURSOR, rbp=STACK + 0x120)
        vm.run(0x1135D95, 0x1135DBD, rsi=CONTROL + 8, rdi=CURSOR)
        raw = vm.peek(OUTPUT, pointer(vm, CURSOR) - OUTPUT)
        group = split(raw)
        check(
            tuple(group) == tags and list(group.values()) == [bytes([n]) for n in value],
            ("selector", place, list(map(hex, group))),
        )
        key, values = run(vm, 0, group[tags[1]][0], group[tags[2]][0], 0xD0F)
        check(vm.peek(PROFILE + 0x45, 1) == group[tags[3]], "separate stage")
        rows.append([*value, key, len(values), digest(raw)])
    write(
        "snapshot-world.json",
        dict(
            scope="Controlled writer input is the same object as the two active player condition readers. The outer context is supplied, as are independent world flags.",
            fields=[[hex(k), hex(off)] for k, off in zip(tags, (16, 17, 68, 69), strict=True)],
            columns="mode place unlock stage effective groups sha256".split(),
            rows=rows,
        ),
    )
    write("snapshot-world-native.json", vm.receipt())
    print("PASS", len(rows), rows[75])


if __name__ == "__main__":
    main()
