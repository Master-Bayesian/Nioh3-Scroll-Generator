"""Exercise immediate primary transitions through replacement of the action pointer."""

from held_routes import init, install, setup
from ki_cast import ARENA, PARAMS
from ki_routes import STEP, Agent, K, select, window
from lab import check, u16, write
from machine import ACTOR, Lab, f, q
from status_factory import mirror, permit, pointer


def prepare(vm):
    init(vm)
    from ki_routes import CLOCK

    vm.put(pointer(vm, Agent + 8) + 0x30, q(CLOCK + 0x3800))
    check(
        mirror(vm, 0x3C14CB8, 0x1A8) == 0x5F9238 and mirror(vm, 0x3C14CB8, 0xF8) == 0x6B644C,
        "actor replacement entry",
    )
    vm.allow(0x70CF94, 0x70CFAF, "direct result")
    vm.allow(0x818788, 0x8187CF, "post choice state")
    for a in (0x70B294, 0x5F7F78, 0x186A08, 0x70B3D8):
        permit(vm, a)


def attempt(vm, r, now, ki, counter=0, end=False, step=1.0):
    vm.put(Agent + 0xE8, q(STEP))
    vm.put(Agent + 0x260, q(0))
    vm.put(Agent + 0xA8, q(int(end)))
    vm.put(Agent + 0x258, q(counter))
    vm.put(Agent + 0x758, q(0))
    vm.put(Agent + 0x348, q(0))
    vm.put(K + 0x14, f(ki))
    slot = select(vm, r, now, step)
    if not slot:
        return None
    v = vm.reg_get("rdi")
    chosen = slot[1]
    ref = vm.cast_ids.get(chosen)
    if not ref or chosen < 100:
        return [*slot[:2], False]
    check(len(ref) == 1, "unique")
    record = vm.peek(ACTOR + 0x20, 8)
    vm.put(ACTOR + 0x20, q(0))
    vm.run(0x70CF94, 0x5F844F, rax=v, rsi=Agent, r14=0, stop_sp_delta=-0x5F0, limit=300000)
    vm.put(ACTOR + 0x20, record)
    check(0x5F9238 in vm.history and 0x6B644C in vm.history and 0x5F7F78 in vm.history, "dispatch")
    before = pointer(vm, Agent + 0x118)
    after = pointer(vm, Agent + 0xE8)
    check(before == STEP and vm.val(before) == u16(r[0], 12), "previous action")
    check(
        after == ARENA + 0x8000 + 256 * ref[0]
        and pointer(vm, after + 0x20) == PARAMS + 336 * ref[0]
        and vm.val(after) == chosen,
        "immediate winner",
    )
    check(
        pointer(vm, Agent + 0x260) == v and pointer(vm, Agent + 0x290) == v, "selected transition"
    )
    return [*slot[:2], True, vm.fp(Agent + 0x2C0)]


def main():
    vm = Lab()
    prepare(vm)
    direct = []
    timing = []
    for name, key, probes in (
        (
            "samurai_switchglaive_moushin",
            25600,
            [(40, -150.266052, 5, 25420), (57, 10.0, 5, 25600), (39, 0.0, 5, 2)],
        ),
        ("soryu", 25199, [(47, -121.0, 7, 25200), (100, 100.0, 3, 25198)]),
        ("soryu", 25198, [(2, -1.0, 0, 25200), (45, 100.0, 0, 25199)]),
    ):
        rows = setup(vm, name)
        install(vm, name)
        for now, k, c, dst in probes:
            result = attempt(vm, rows[key], now, k, c)
            check(
                result[1] == dst and result[2] == (dst != 2) and (dst == 2 or result[3] == now),
                ("direct commit", name, key, dst, result),
            )
            direct.append([name, key, now, k, c, result])
    name = "samurai_switchglaive_moushin"
    rows = setup(vm, name)
    for stance in (0, 1, 2):
        install(vm, name, stance=stance)
        r = rows[25600]
        for ki in (-150.266052, 0.0, 1.0):
            for t in (39, 40, 41, 48, 56, 57):
                vm.put(Agent + 0xE8, q(STEP))
                vm.put(K + 0x14, f(ki))
                vm.put(Agent + 0x258, q(5))
                slot = window(vm, r, t)
                pending = bool(vm.val(Agent + 0xA8) & 0x8000)
                check(not pending and 0xABCB04 not in vm.history, "no queue")
                dst = (
                    (25716, 25715, 25420)[stance]
                    if t >= 40 and ki <= 0
                    else 25600
                    if t == 57
                    else 2
                )
                check((slot[1] if slot else 2) == dst, ("window", stance, ki, t, dst, slot))
                committed = attempt(vm, r, t, ki, 5)
                check(
                    committed[1] == dst and committed[2] == (dst != 2),
                    ("winner", stance, ki, t, dst, committed),
                )
                timing.append([stance, ki, t, slot[0] if slot else None, committed])
    print("checks", len(timing), len(direct), sum(x[-1][2] for x in timing + direct), flush=True)
    write(
        "held-commit.json",
        dict(
            scope="Ordered local primary selection, no queued input. The virtual dispatch runs from a non-null decision to replacement of the action record. A null optional actor link at entity +20 and an empty movement subobject are supplied. Idle code 2 is not dispatched. Does not drive the external scheduler or later side effects.",
            direct_columns="name action clock Ki counter selection".split(),
            direct=direct,
            selection="edge destination dispatched previous_clock_if_dispatched".split(),
            timing_columns="stance Ki clock ordinary_window_edge selection".split(),
            timing=timing,
        ),
    )
    write("held-commit-native.json", vm.receipt())


if __name__ == "__main__":
    main()
