"""Connect the two item-use trigger branches to the installed region and source tables."""

from itertools import product

from groups import add, clear, dispatch
from lab import check, p32, u16, write
from machine import ACTOR, BANK, SCRATCH, STATE, Lab, fl, same
from progress_bonus import choose
from status_domain import MEM
from status_insert import reset, tick, walk
from status_source import sources

PARAMS = [
    (0x27D, 0x312, 0xD60F, 0xC990, 0x6CC, 0x7A8, 0x56EEF7, 0x56EF8C),
    (0x31C, 0x2D6, 0x8606, 0x3B28, 0x6CD, 0x7AC, 0x56EF8C, 0x56F021),
]


def branch(vm, i, n, progress, flag, force_group):
    key, status, group, other, bit, amt, start, end = PARAMS[i]
    choose(vm, group, n, progress)
    base = vm.run(0x3F1378, rcx=group)
    clear(vm)
    vm.put(BANK + bit, b"\0")
    vm.put(BANK + amt, p32(0))
    if flag:
        add(vm, other, 1)
    if force_group is not None or base:
        add(vm, group, force_group if force_group is not None else base)
    dispatch(vm)
    active = bool(vm.peek(BANK + bit, 1)[0])
    number = vm.fp(BANK + amt)
    check(
        active == flag and number == (force_group if force_group is not None else base),
        "trigger field",
    )
    expected = flag or number > 0
    vm.put(MEM + 8, p32(0x1E))
    vm.run(
        start,
        0x2523BB if expected else end,
        stop_sp_delta=-0x1C0 if expected else 0,
        r13=STATE,
        rsi=ACTOR,
        rbx=0,
        r14=0xFFFF,
        rbp=SCRATCH + 0x1000,
        xmm12=0.0,
        limit=100000,
    )
    obj = [p for k, p in walk(vm) if k == status]
    check(len(obj) == int(expected) and (0x251108 in vm.history) == expected, "trigger decision")
    out = dict(
        source=hex(key),
        points=n,
        progress=progress,
        flag=flag,
        field=number,
        table_value=base,
        entered=expected,
    )
    if expected:
        p = obj[0]
        check(u16(vm.peek(p + 0x74, 2)) == key and 0x3F1378 in vm.history, "source identity")
        same(
            vm.fp(p + 0xA8),
            fl(1 + (1 if i == 0 else -1) * fl(base * fl(0.001))),
            "medicine coefficient",
        )
        same(vm.fp(p + 0x20), 900.0, "medicine duration")
        out.update(coefficient=vm.fp(p + 0xA8), duration=vm.fp(p + 0x20))
    return out


def main():
    vm = Lab()
    sources(vm)
    cases = []
    for i, progress, n, flag in product(
        (0, 1),
        range(0, 9000, 1000),
        (0, 9, 10, 39, 40, 89, 90, 149, 150, 229, 230, 329, 330, 459, 460, 619, 620, 799, 800),
        [False, True],
    ):
        reset(vm)
        r = branch(vm, i, n, progress, flag, None)
        state = tick(vm, 0)
        check(state["count"] == int(r["entered"]), "item counts")
        cases.append(r)
    controls = []
    for i, n, flag, field in product((0, 1), (0, 800), (False, True), (1, 200)):
        reset(vm)
        controls.append(branch(vm, i, n, 8000, flag, field))
    mixed = []
    for x in (0, 1000, 2000, 4000, 5000, 8000):
        reset(vm)
        rows = [branch(vm, i, 800, x, False, None) for i in (0, 1)]
        state = tick(vm, 0.0)
        check(state["count"] == 2, "two objects")
        same(state["coefficient"], rows[0]["coefficient"], "application")
        for v in state["received"]:
            same(v, rows[1]["coefficient"], "defense")
        mixed.append(
            dict(
                progress=x,
                outgoing=state["coefficient"],
                received=state["received"][0],
                count=state["count"],
            )
        )
    print(len(cases), len(controls), mixed[::2])
    write(
        "medicine.json",
        dict(
            scope="D+6CC/6CD boolean and +7A8/+7AC numeric controls. Group value injected after the authentic point calculation. Independent one-key point views for each group. Item-type eligibility before +56EEF7 and post-insertion UI notifications are outside the slice.",
            checks=len(cases),
            examples=[
                r for r in cases if r["progress"] in (0, 2000, 8000) and r["points"] in (0, 90, 800)
            ],
            controls=controls,
            mixed=mixed,
        ),
    )
    write("medicine-native.json", vm.receipt())


if __name__ == "__main__":
    main()
