"""Turn accepted contacts into successive elemental states under explicit coating switches."""

from contextlib import contextmanager

from channel_contact import TARGET, H, advance_target, fresh, hit, lookup, strike
from coating import ELEMENTS, IDS, cast, materialize
from confusion import setup, state
from lab import check, write
from machine import q
from scene_contact import VITAL
from status_factory import pointer
from status_insert import walk


def observe_periodic(vm):
    # Keep the same HP for every isolated contact. Retain outgoing periodic requests separately.
    import unicorn as u

    vm.pulses = []

    def capture(uc, pc, n, data):
        sp = vm.reg_get("rsp")
        ret = pointer(vm, sp)
        check(
            ret == 0x231C1AB and pointer(vm, vm.reg_get("r8") + 8) == TARGET, "fire pulse recipient"
        )
        vm.pulses.append([vm.reg_get("edx"), vm.reg_get("r9d")])
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", ret)

    vm.uc.hook_add(u.UC_HOOK_CODE, capture, begin=0x2287BBC, end=0x2287BBC)
    return vm


@contextmanager
def display(vm):
    from lab import p32
    from machine import ACTOR

    presentation = 0x4FC00000
    vm.buffer(presentation, 0xA000)
    vm.put(presentation, bytes(0xA000))
    # Separation of entity-held display models from the equipment copied into the vital owner.
    original = vm.peek(VITAL + 0x590, 0x1EE8)
    ptr = ACTOR + 0xA00 + 0x9F60
    old_display = vm.peek(ptr, 16)
    vm.put(ptr, q(presentation) + p32(0) + p32(1))
    try:
        yield
    finally:
        vm.put(ptr, old_display)
    check(original == vm.peek(VITAL + 0x590, 0x1EE8), "owner gear unchanged")


def switch(vm, kind):
    j = ELEMENTS.index(kind)
    owner = VITAL + 0x2DC0
    old = pointer(vm, owner + 0x398)
    if old:
        materialize(vm, VITAL, 1.0)
        materialize(vm, VITAL, 0.0)
    with display(vm):
        cast(vm, j)
    current = pointer(vm, owner + 0x398)
    check(current and current != old and (IDS[j], current) in walk(vm, owner), "new source")
    vm.external_status[VITAL] = set(walk(vm, owner))
    fields = materialize(vm, VITAL)
    check(fields == [kind, kind, 30, 30], ("selector", kind, fields))
    return fields


def coated(vm, p, order, gap=1.0):
    key = fresh(vm, coating=None, profile=p)
    vm.put(H, q(TARGET))
    rows = []
    vm.pulses.clear()
    for k in order:
        fields = switch(vm, k)
        steps = []
        for n in range(100):
            r = hit(vm, key, 0.0, t=k)
            data = r[1][0]
            check(data[0] == k and data[1] == r[0][5], "source and deposit")
            steps.append([r[0][:3], data[1], data[3], r[2][2]])
            if data[3]:
                check(r[2][0] == 1, "verified")
                break
            check(data[1] > 0, "positive channel input")
            advance_target(vm, gap, k)
        now = state(vm)
        following = strike(vm, *lookup(vm, key))[4][:3]
        check(
            len(steps) == (13 if k == 1 else 15)
            and steps[-1][2]
            and not any(s[2] for s in steps[:-1]),
            "crossing",
        )
        check(now[-1] == len(rows) + 1, ("active", k, now, order))
        check(all(step[0] == steps[0][0] for step in steps), ("prior state", k, steps))
        print(gap, k, len(steps), steps[-1][0], now[-1], following, flush=True)
        rows.append([k, fields, steps, now, following, list(vm.pulses)])
        vm.pulses.clear()
    return rows


def main():
    vm, stage, p = setup()
    observe_periodic(vm)
    orders = [(1, 2, 22, 0), (22, 1, 2, 0), (0, 22, 1, 2), (2, 0, 22, 1)]
    rows = [[gap, order, coated(vm, p, order, gap)] for gap in (1.0, 15.0) for order in orders]
    check(rows[0][-1][0][4] == [873.0, 223.0, 1096.0], "single channel")
    check(
        [segment[4][2] for segment in rows[0][-1]] == [1096.0, 1482.0, 1800.0, 1800.0],
        "exact post-state",
    )
    write(
        "channel-mix.json",
        dict(
            scope="741/4 training profile at 565. Accepted contacts, independent source switches, immediate registration, fixed target and no lethal exit. Only target time advances between noncrossing contacts.",
            columns="gap order segments".split(),
            segments="channel coating steps state following separate_periodic_requests".split(),
            steps="packet buildup crossed remaining".split(),
            rows=rows,
        ),
    )
    write("channel-mix-native.json", vm.receipt())
    write("channel-mix-placement-native.json", stage.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
