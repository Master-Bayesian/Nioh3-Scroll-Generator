"""Match the current editor's complete selector fields to the game's original field writer."""

from lab import check, digest, p32, u32, write
from machine import STACK, Lab, q
from scene_weapons import load_record
from snapshot_more import CURSOR, DEEP, OUTPUT, ROOT, pointer, setup, split
from wear import ORDER

EMPTY = 0xFFFFFFFF
WIDTH = 316


def emit(vm, style, pages, cores):
    src = b"".join(p32(v) for v in [style, *pages[0], *pages[1], *cores])
    check(len(src) == 45 * 4, "shape")
    vm.put(DEEP + 0x23B62C, src)
    vm.put(OUTPUT - 16, b"\xcd" * (WIDTH + 64))
    vm.put(CURSOR, q(OUTPUT) + q(OUTPUT + WIDTH + 32))
    vm.run(
        0x11298D1,
        0x1129CF9,
        r12=ROOT,
        rdi=CURSOR,
        rdx=OUTPUT + WIDTH + 32,
        r8=OUTPUT,
        rbx=0,
        rbp=STACK + 0x119,
    )
    check(
        pointer(vm, CURSOR) == OUTPUT + WIDTH
        and vm.peek(OUTPUT - 16, 16) == vm.peek(OUTPUT + WIDTH, 16) == b"\xcd" * 16,
        "cursor and guard bands",
    )
    raw = vm.peek(OUTPUT, WIDTH)
    t = split(raw)
    check(list(t) == [0xF39D4F09, 0x6B52DB66, 0xAB0E9943] and t[0xF39D4F09] == p32(style), "tags")
    equipment = t[0x6B52DB66]
    active = t[0xAB0E9943]
    check(
        u32(equipment) == 2 and u32(active) == 10 and len(equipment) == 164 and len(active) == 124,
        "outer count",
    )
    for j, page in enumerate(pages):
        p = split(equipment[4 + 80 * j : 84 + 80 * j])
        check(p == {0x54B78304: p32(17) + b"".join(map(p32, page))}, "page")
    for j, v in enumerate(cores):
        check(split(active[4 + 12 * j : 16 + 12 * j]) == {0x36BFE4B6: p32(v)}, "core")
    return digest(raw)


def main():
    vm = Lab()
    setup(vm)
    vm.allow(0x11298D1, 0x1129CF9, "equipment and core selections")
    source = load_record("owned-replay")["rows"]
    editor = load_record("owned-selectors")["rows"]
    check(len(editor) == len(source) == 384, "all projections")
    cases = []
    for w, r in zip(source, editor):
        check(w[:3] == r[:3], "joined keys")
        bag = w[3]
        pages = [[EMPTY] * 17 for _ in range(2)]
        for slot, ix in zip(ORDER, bag[:11]):
            pages[0][slot] = 20 + ix
        pages[1][13] = 20 + bag[11]
        cores = [20 + i for i in bag[12:]] + [EMPTY, EMPTY]
        check(pages == r[3] and cores[-2:] == r[4], "all reserved slots")
        actual = emit(vm, 0, pages, cores)
        check(actual == r[5], ("selector digest", w[:3], actual, r[5]))
        cases.append([*w[:3], actual])
    other = [[j + 100 * i for j in range(17)] for i in range(2)]
    tests = [
        emit(vm, style, other, list(range(8)) + tail)
        for style, tail in ((0, [EMPTY, EMPTY]), (1, [EMPTY, EMPTY]), (1, [11, 12]), (1, [12, 11]))
    ]
    check(len(set(tests)) == 4, "reserved and style controls")
    check(len({v[3] for v in cases}) == 192, "allocation does not alter selectors")
    write(
        "snapshot-selectors.json",
        dict(
            scope="316 bytes across three complete TLVs from the PC 3.01.01 synthetic in-memory editor and native field writer. Includes two untouched reserved core entries.",
            fields=[["0xf39d4f09", 4], ["0x6b52db66", 164], ["0xab0e9943", 124]],
            comparisons=len(cases),
            distinct=192,
            examples=cases[:2] + cases[-2:],
            controls=tests,
        ),
    )
    write("snapshot-selectors-native.json", vm.receipt())


if __name__ == "__main__":
    main()
