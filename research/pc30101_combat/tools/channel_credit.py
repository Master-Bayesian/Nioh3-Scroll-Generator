"""Check the order of damage, buildup, credit, confirmation and scheduled payment."""

from channel_cases import rates
from channel_contact import (
    CTX,
    TARGET,
    advance_target,
    clear_receiver,
    describe,
    init,
    receiver,
    register,
    settle,
    setup_peer,
    toggle,
)
from combat_stacks import link
from curves import by_key, interp
from ignition import enable
from ignition_chain import bind, run
from ignition_set import sources
from lab import check, i32, p32, write
from machine import ACTOR, BANK, PACKET, fl, q, same
from motion_source import i16
from received import extract
from status_factory import pointer
from training_targets import create

PLANS = ("ninja_water_sword_water", "talons_ranretsu_ren")
FIELDS = (0x674, 0x688, 0x69C)


class Channel:
    def __init__(self, profile, grades=None, relation="opposed"):
        self.profile = profile
        self.grades = grades
        self.relation = relation

    def prepare(self, vm):
        clear_receiver(vm)
        for a in (ACTOR, TARGET):
            vm.put(a + 0xB0, q(0))

    def bind(self, vm):
        link(vm, 1, peer=False)
        setup_peer(vm)
        toggle(vm, True)
        receiver(vm, self.profile)
        self.rates = rates(vm)
        vm.put(ACTOR + 0xB0, q(CTX + 0x9200))
        vm.put(TARGET + 0xB0, q(CTX + 0x9600))
        vm.put(CTX + 0x9210, p32(1))
        vm.put(CTX + 0x9610, p32(1 if self.relation == "equal" else 2))
        if self.relation == "absent":
            vm.put(ACTOR + 0xB0, q(0))
        check(self.relation in ("opposed", "equal", "absent"), "comparison input")
        self.initial = [i32(vm.peek(BANK + offset, 4)) for offset in FIELDS]
        if self.grades:
            for offset, n in zip(FIELDS, self.grades, strict=True):
                vm.put(BANK + offset, p32(n & 0xFFFFFFFF))

    def update(self, vm, frames):
        for _ in range(frames):
            advance_target(vm, 1.0)

    def deposit(self, vm):
        before = describe(vm)
        data = settle(vm)
        after = describe(vm)
        row = vm.peek(pointer(vm, PACKET + 0x190), 20)

        def motion(offset):
            return fl(fl(i16(row, offset) * fl(0.01)) * 500.0)

        pos = int(fl(motion(16) + motion(18))) if data[0] in (0, 1, 2, 22) else int(motion(16))
        vm.audit = {
            "position": pos,
            "grades": [i32(vm.peek(BANK + o, 4)) for o in FIELDS],
            "extra_grades": [i32(vm.peek(BANK + o, 4)) for o in (0x680, 0x600)],
        }
        return [before, data, after, vm.audit]


def create_vm():
    vm = enable(register(init()), commands=False)
    sources(vm)
    vm.bindings = bind(vm)
    import unicorn as u

    vm.grids = by_key(vm.ar, True)

    def observe(uc, ip, n, data):
        v = vm.audit

        def put(key, x):
            check(key not in v, ("duplicate", key))
            v[key] = x

        if ip == 0x92EE12:
            check((vm.reg_get("r12") & 0xFFFFFFFF) == v["position"], "motion coordinate")
            put("hit", vm.xmm(6))
            put("base", vm.xmm(8))
        if ip == 0x92F0C3:
            put("extra", vm.xmm(6))
        if ip == 0x92F339:
            put("side", vm.xmm(10))
        if ip == 0x92F34C:
            put("merge", vm.xmm(8))
        if ip == 0x92F605:
            put("packet", vm.xmm(8))
        if ip == 0x599B97:
            put("owner", vm.xmm(1))
        if ip == 0x599BD4:
            put("credit", [vm.xmm(1), vm.xmm(2)])

    for k in (0x92EE12, 0x92F0C3, 0x92F339, 0x92F34C, 0x92F605, 0x599B97, 0x599BD4):
        vm.uc.hook_add(u.UC_HOOK_CODE, observe, begin=k, end=k)
    return vm


def replay(vm, plan, c, **kwargs):
    z = run(vm, plan, receiver=c, coating=True, **kwargs)
    procs = []
    for j, row in enumerate(z["steps"]):
        previous, data, after, v = row["channel"]
        check(data[0] == 1 and data[2] == row["output"][1], ("water owner", data, row["output"]))
        check(previous[0] != 1 or not data[3], "active trigger")
        if data[3]:
            procs.append(j + 1)
            check(after[2] == 100.0 and after[0] != 1, "threshold before activation")
        if j in procs:
            check(previous[0] == 1, "confirmed by next contact")

        def gain(k, g):
            if g < 0:
                return 0.0
            return fl(interp(vm.grids[k], v["position"], g) * vm.cfg[0xDA2B])

        a, b, d = v["grades"]
        general, active = v["extra_grades"]
        hit = fl(gain(0x5C68, general) + gain(0x5C68, a)) if data[2] > 0 else 0.0
        prior = gain(0x6342, active) if after[0] == 1 else 0.0
        proc = fl(gain(0x6342, b) + gain(0xE465, d)) if data[3] else 0.0
        same(v["hit"], hit, ("water damage", v))
        same(v["extra"], fl(fl(hit + prior) + proc), ("water threshold", v))
        check(("side" in v) == (c.relation == "opposed"), ("actor classes", v))
        extra = fl(v["extra"] + v["side"]) if "side" in v else 0.0
        same(v["merge"], fl(v["base"] + extra), ("opposed only", v))
        same(v["credit"][0], fl(v["packet"] * v["owner"]), "positive modifier lane")
        expected = (
            fl(row["scheduled"][0] + fl(sum(v["credit"]))) if z["recover"] else row["scheduled"][0]
        )
        same(row["credited"][0], min(row["before"][1], expected), "credited")
    z.update(procs=procs, relation=c.relation, rates=c.rates, initial_grades=c.initial)
    print(plan, c.grades, c.relation, z["hits"], z["total"], procs, z["tail"][-1], flush=True)
    return z


def main():
    vm = create_vm()
    stage = create()
    p = extract(stage, (741, 4), 565)
    methods = (
        ("baseline", None),
        ("damage", (9, -1, -1)),
        ("specific", (-1, 9, -1)),
        ("generic", (-1, -1, 9)),
        ("combined", (9, 9, 9)),
    )
    out = {}
    for plan in PLANS:
        rows = {name: replay(vm, plan, Channel(p, g)) for name, g in methods}
        for relation in ("equal", "absent"):
            rows[relation] = replay(vm, plan, Channel(p, (9, 9, 9), relation))
        totals = [z["total"] for z in rows.values()]
        check(
            totals
            == (
                [8336, 8479, 8357, 8474, 8629, 8336, 8336]
                if plan == PLANS[0]
                else [13079, 13149, 13089, 13159, 13238, 13079, 13079]
            ),
            "conditional credits",
        )
        n = 18 if plan == PLANS[0] else 11
        check(
            all(z["procs"] == [n] and z["initial_grades"] == [-1] * 3 for z in rows.values()),
            "activation point",
        )
        for kind in ("specific", "generic"):
            base = rows["baseline"]["steps"]
            candidate = rows[kind]["steps"]
            check(
                candidate[n - 1]["credited"][0] > base[n - 1]["credited"][0], "award at threshold"
            )
            check(
                all(
                    a["output"] == b["output"] for a, b in zip(base[:n], candidate[:n], strict=True)
                ),
                "no retroactive change",
            )
            check(
                all(
                    a["credited"] == b["credited"]
                    for a, b in zip(base[: n - 1], candidate[: n - 1], strict=True)
                ),
                "payment before proc",
            )
        for kind in ("equal", "absent"):
            check(
                all(
                    v["credited"] == b["credited"] and v["output"] == b["output"]
                    for v, b in zip(rows[kind]["steps"], rows["baseline"]["steps"], strict=True)
                ),
                "isolated classes",
            )
        out[plan] = rows
    write(
        "channel-credit.json",
        dict(
            scope="Current water applications with a nominated target, one update per interval unit. Synthetic grade probes under an explicit relation. Damage before deposit and credit before confirmation.",
            keys={hex(k): vm.grids[k] for k in (0x5C68, 0x6342, 0xE465)},
            option=vm.cfg[0xDA2B],
            rows=out,
        ),
    )
    write("channel-credit-native.json", vm.receipt())
    write("credit-placements-native.json", stage.receipt())
    print("PASS", sum(len(rows) for rows in out.values()))


if __name__ == "__main__":
    main()
