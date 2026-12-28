"""Replay the positive motion test that consumes two one-use status classes."""

from itertools import product

from event_trigger import H, enable, event, load_items, new, tick, walk
from lab import check, p16, u16, write
from machine import ACTOR, PACKET, STACK, q
from scene_contact import VITAL, init, lookup, strike
from status_factory import permit, pointer


def install(vm):
    for k in (
        0xABB628,
        0x25FBB4,
        0x69A094,
        0x210C10,
        0x2308150,
        0x25010C,
        0x250194,
        0x262B1C,
        0x6FB6B4,
    ):
        permit(vm, k)
    vm.allow(0x932561, 0x93258D, "local action flag")
    vm.allow(0x939F52, 0x93A006, "resolved source, positive motion and one-use removal")


def resolve(vm, override=None, flags=None):
    check(pointer(vm, PACKET + 0x28) == ACTOR, "retained owner")
    a = pointer(vm, PACKET + 0x190)
    saved = vm.peek(a + 0x10, 4)
    original = vm.peek(PACKET + 0x296, 3)
    if flags is not None:
        vm.put(PACKET + 0x296, bytes(flags))
    if override is not None:
        vm.put(a + 0x10, b"".join(p16(x & 65535) for x in override))
    motion = [int.from_bytes(vm.peek(a + t, 2), "little", signed=True) for t in (0x10, 0x12)]
    before = walk(vm, H)
    vm.run(0x932561, 0x93258D, rcx=PACKET, rbp=STACK + 0x200)
    gate = vm.peek(STACK + 0x180, 1)
    check(bool(gate[0]) == any(vm.peek(PACKET + 0x296, 3)), "packet gate")
    prior = vm.peek(0x4E3C630, 8)
    vm.put(0x4E3C630, q(vm.arts_allocator))
    vm.put(vm.arts_allocator + 0x458, q(0xA882DC))
    vm.run(
        0x939F52,
        0x93A08A if gate[0] else 0x93A006,
        r13=PACKET,
        rbp=STACK + 0x200,
        r15=0,
        xmm12=0.0,
        limit=150000,
        frame={0x180: gate},
    )
    vm.put(0x4E3C630, prior)
    after = walk(vm, H)
    removed = [x for x in before if x not in after]
    tested = 0x2308150 in vm.history
    vm.put(a + 0x10, saved)
    applied = list(vm.peek(PACKET + 0x296, 3))
    vm.put(PACKET + 0x296, original)
    check(tested == bool(removed) and all(p in vm.retired for _, p in removed), "object retirement")
    vm.external_status[VITAL] = set(after)
    return [
        motion,
        applied,
        tested,
        [[hex(k), hex(u16(vm.peek(p + 0x74, 2)))] for k, p in removed],
        list(map(lambda r: hex(r[0]), after)),
    ]


def main():
    vm = enable(init())
    install(vm)
    load_items(vm)
    rows = []
    for style in (0, 1):
        for v, flags in product(
            (None, (0, 0), (1, 0), (0, 1), (-1, -1), (-1, 1), (1, -1)),
            (None, (1, 0, 0), (0, 1, 0), (0, 0, 1), (1, 1, 1)),
        ):
            _, hit = new(vm, style, switch=True)
            event(vm, "change")
            tick(vm)
            r, h = lookup(vm, hit)
            change = []

            def settle(vm, res):
                change.append(resolve(vm, v, flags))

            first = strike(vm, r, h, settle=settle)[4][:3]
            tick(vm)
            second = strike(vm, r, h)[4][:3]
            x = change[0]
            trigger = max(x[0]) > 0 and not any(x[1])
            if flags is None:
                check(x[1] == [0, 0, 0], "unmodified action")
            if v is None:
                check(x[0] == ([26, 16], [25, 15])[style], "unmodified motion")
            check(
                x[2] == trigger and x[3] == ([["0x16b", "0x1a1"]] if trigger else []), "spend gate"
            )
            check(
                first[2] == (583, 518)[style]
                and second[2] == ((550, 489)[style] if trigger else first[2]),
                "second contact",
            )
            rows.append([style, hit, v is None, flags is None, first, *x, second])
    check(len(rows) == 70 and sum(r[7] for r in rows) == 10, "consumption census")
    write(
        "change-consumption.json",
        dict(
            scope="Two accepted contacts with one change event. Motion and packet gate overrides are local to the post-contact block and are restored before the second contact. The source controller F1 query is false. No hit scheduling or attack cancellation inferred.",
            columns="style hit original_motion original_flags first motion flags consumed retired remaining second".split(),
            rows=rows,
        ),
    )
    write("change-consumption-native.json", vm.receipt())
    print("PASS", len(rows), rows[0], rows[35])


if __name__ == "__main__":
    main()
