"""Replay scheduled Spirit Force costs and contact credit over the two legacy ignition routes."""

from held_scores import bind
from ignition import WATER, advance, enable, imbue, impact, mount, status
from ignition_set import FIXED, sources, wear
from lab import check, u16, write
from machine import BANK, STATE, fl
from scene_contact import VITAL, init, lookup, natural
from sustain_profile import PLANS
from sustain_runs import Hold, seal


def elapsed(name, left, right):
    a, t = left
    b, u = right
    if name == WATER:
        check(
            a == b or b == 25257 or b == a + 1 or (a, b) in ((25254, 25253), (25256, 25255)),
            ("water edge", a, b),
        )
    else:
        check(a in (25309, 25311) and b in (25309, 25311), "talon edge")
    frames = u - t if a == b and t < u else u
    check(
        frames in ((3, 5, 7, 8, 12, 23) if name == WATER else (4, 6, 7, 12, 16)),
        ("nominal gap", name, left, right, frames),
    )
    return frames


def run(
    vm,
    plan,
    initial=500.0,
    recover=True,
    slots=FIXED,
    disabled=False,
    coating=False,
    receiver=None,
    collect_more=None,
):
    name, code, groups = vm.bindings[plan]
    if receiver:
        receiver.prepare(vm)
    label = wear(vm, code, slots, collect_more=collect_more)
    if disabled:
        check(label[1], "positive set ablation")
        vm.put(BANK + 0xDE, b"\0")
    mount(vm, initial, recover)
    if coating:
        imbue(vm, 1, 1.0)
    if receiver:
        receiver.bind(vm)
    _, a, b, _ = PLANS[plan]
    rows = {x: vm.cast_rows[vm.cast_ids[x][0]] for x in range(a, b + 1)}
    previous = None
    steps = []
    moves = []

    def enter(k, r):
        moves.append(natural(vm, r[0], vm.prior, vm.kind, VITAL))
        vm.prior = r[0]

    def contact(k, j, r):
        nonlocal previous
        t = groups[k][j]
        hit = t["hit"]
        matched, h = lookup(vm, hit)
        check(matched[0] == r[0], "phase membership")
        clock = (k, u16(h, 8))
        frames = 0 if previous is None else elapsed(name, previous, clock)
        values = advance(vm, frames)
        if receiver:
            receiver.update(vm, frames)
        previous = clock
        z = impact(vm, r, h, move=moves[-1], coating=coating, receiver=receiver)
        z.update(id=t["id"], gap=frames, clock=clock, trace=seal(values))
        steps.append(z)

    trace = Hold(vm, plan, rows, owner=VITAL, contact=contact, enter=enter).run()
    total = 0.0
    for z in steps:
        total = fl(total + z["output"][2])
        check(z["output"][0] + z["output"][1] == z["output"][2], "components")
    check(len(steps) == len(trace.hits) > 1 and trace.current <= 0, "paid route")
    tail = advance(vm, 12)
    check(not any(status(vm)[2:]), "complete payment")
    return dict(
        setup=label,
        disabled=disabled,
        initial=initial,
        recover=recover,
        coating=coating,
        ki=vm.val(STATE + 0x1C),
        payments=seal(trace.trace),
        terminal=trace.current,
        hits=len(steps),
        frames=sum(r["gap"] for r in steps),
        total=total,
        tail=tail,
        steps=steps,
    )


def main():
    vm = enable(init())
    sources(vm)
    vm.bindings = bind(vm)
    rows = {}
    for plan in ("ninja_water_sword_water", "talons_ranretsu_ren"):
        out = {}
        for tag, opt in (
            ("default", {}),
            ("ablation", dict(disabled=True)),
            ("empty", dict(initial=0.0)),
            ("off", dict(recover=False)),
            ("empty_off", dict(initial=0.0, recover=False)),
            ("full", dict(initial=1000.0)),
            ("six", dict(slots=FIXED[:-1])),
            ("reduction", dict(slots=FIXED[:-1] + (10,))),
            ("coating", dict(coating=True)),
            ("repeat", {}),
        ):
            z = run(vm, plan, **opt)
            print(plan, tag, z["hits"], z["frames"], z["total"], z["tail"][-1], flush=True)
            if tag == "repeat":
                check(z == out["default"], "isolated reset")
            else:
                out[tag] = z
        check(
            out["empty_off"]["total"] == out["ablation"]["total"] < out["default"]["total"],
            "cannot pay from empty",
        )
        check(
            out["default"]["total"] > out["off"]["total"]
            and out["empty"]["total"] > out["empty_off"]["total"],
            "recovery changes score",
        )
        check(
            out["six"]["setup"][1] == 0 and out["reduction"]["setup"][1] == 1,
            "authentic thresholds",
        )
        check(len({z["payments"] for z in out.values()}) == 1, "separate Ki")
        check(
            any(
                z["before"][2] and z["scheduled"][2] != z["before"][2]
                for z in out["default"]["steps"]
            ),
            "unpaid remainder replaced",
        )
        rows[plan] = out
    write(
        "ignition-chain.json",
        dict(
            scope="Generated weapons and source equipment. Current action start clocks with the historical nominal earliest-exit route. Contact before subsequent resource update. Fixed target and switch 15 explicit. No ailment accumulation, idle regeneration or time limit. Ablation clears only DE.",
            rows=rows,
        ),
    )
    write("ignition-chain-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
