"""Settle the ordinary, surviving receiver for a bounded sequence before history dispatch."""

from lab import check, write
from machine import PACKET, PLAYER, STACK, fl
from received import OWNER, TARGET, TARGETS, create, extract, receive
from status_factory import permit, pointer
from stock import CONTROL, lab, make, pieces
from water_loadout import context, series

P = PACKET


def enable(vm):
    for addr in (
        0xA97698,
        0x6F9088,
        0x6F9118,
        0x9324B4,
        0x699534,
        0x3F1F5C,
        0x18A254,
        0x18A34C,
        0x18A384,
        0xA68AD4,
        0xA68AEC,
        0x1748F0,
        0x3F29E8,
        0x6A50C,
        0x6B53EC,
        0x6172D4,
        0x25FBB4,
        0x32F444,
        0x32F458,
        0x2289B54,
        0x1B2B35C,
        0x1EBFE0,
    ):
        permit(vm, addr)
    vm.allow(0x1AFD058, 0x1AFD068, "minimum Ki reduction")
    vm.allow(0x932AF2, 0x932B6E, "choose first receiver channels")
    vm.allow(0x934114, 0x93412F, "first HP application")
    vm.allow(0x934733, 0x9347D4, "current then maximum Ki application")


def pools(vm):
    return (pointer(vm, OWNER + 0x58), vm.fp(OWNER + 0xAC), vm.fp(OWNER + 0x120))


def apply(vm, hit):
    start = pools(vm)
    hp, ki, used = start
    check(
        pointer(vm, P + 0x1C8) == TARGET
        and pointer(vm, TARGET + 0x3A0) == OWNER
        and pointer(vm, OWNER) == TARGET,
        "recipient link",
    )
    check(
        vm.val(P + 0x1E4) != 1
        and vm.peek(P + 0x2AE, 2) == bytes(2)
        and vm.peek(P + 0x2A5, 1) == b"\0",
        ("other receiver policy", vm.val(P + 0x1E4), vm.peek(P + 0x2AE, 2), vm.peek(P + 0x2A5, 1)),
    )
    vm.run(0x932AF2, 0x932B6E, rax=OWNER, r13=P, r12=1, rbp=STACK + 0x200)
    a, b, c = [vm.xmm(i) for i in (15, 13, 9)]
    check(
        vm.reg_get("rax") == OWNER + 0x38 and pointer(vm, STACK + 0x1E8) == OWNER + 0x38,
        "selected health root",
    )
    v = hit["value"]
    check([a, b, c] == [v[2], fl(v[4] + v[3]), v[6]], "final channels")
    top = vm.fp(OWNER + 0xB0)
    check(
        0 <= a < hp and 0 <= b < ki and 0 <= used + c < top,
        "survival and uninterrupted eligibility",
    )
    vm.run(0x934114, 0x6F90C2, rsi=OWNER + 0x38, r13=P, xmm15=a, stop_sp_delta=-0xF0)
    check(pointer(vm, OWNER + 0x58) == hp - int(a), "HP application")
    vm.run(0x934733, 0x9347D4, r13=P, r15=0, r12=1, xmm12=0.0, xmm13=b, xmm9=c)
    end = pools(vm)
    avail = fl(top - fl(used + c))
    check(
        end == (hp - int(a), min(fl(ki - b), avail), fl(used + c)),
        ("resource deltas", start, (a, b, c), end, avail),
    )
    return [*start, a, b, c, *end]


def evaluate(vm, bag, profile, key, *, prior=None, defense=None, roster=CONTROL, count=3):
    attr, mask, pair = key
    state = make(vm, bag, mask, pair, attr, roster=roster)
    context(vm)
    marker = vm.val(PLAYER + 0xAC)
    receive(
        vm,
        profile,
        prior["current"] if prior else None,
        prior["current_ki"] if prior else None,
        defense,
    )
    check(vm.val(PLAYER + 0xAC) == marker, "source Magic survived")
    log = []

    def live(v, hit):
        log.append(apply(v, hit))

    series_result = series(vm, limit=count, settle=live)
    check(
        len(log) == 2 * count and log[0][0] - log[-1][6] == series_result["sums"][2], "all payments"
    )
    check(all(a[6:] == b[:3] for a, b in zip(log, log[1:])), "continuity")
    check(vm.val(PLAYER + 0xAC) == marker, "independent resource owner")
    return dict(
        projection=state["payload"],
        damage=[p[12][2] for p in series_result["packets"]],
        pool=log,
        totals=series_result["sums"],
        player_end=series_result["steps"][-1][10],
    )


def main():
    import json

    from lab import RECORDS

    old = json.loads((RECORDS / "training-targets.json").read_bytes())
    stage = create()
    vm = lab(False)
    enable(vm)
    bag = pieces()
    out = []
    key = (1, 31, 1)
    for i, loc in enumerate(TARGETS):
        profile = extract(stage, loc, 565)
        prior = old["cases"][i]["previous"]
        cases = []
        for name, other, amt in (
            ("base", False, 3),
            ("prior_defense", True, 3),
            ("prior_pool", False, 1),
            ("repeat", False, 3),
        ):
            r = evaluate(
                vm,
                bag,
                profile,
                key,
                defense=prior["base"][3] if other else None,
                prior=prior if name == "prior_pool" else None,
                count=amt,
            )
            print(loc, name, r["damage"], r["pool"][-1][6:], flush=True)
            if name == "repeat":
                check(cases[0][1] == r, "full restoration")
            else:
                cases.append([name, r])
        base, defonly, both = (c[1] for c in cases)
        check(
            base["damage"] == [[839, 758, 516, 516, 566, 566], [830, 749, 511, 511, 560, 560]][i],
            "baseline damage",
        )
        check(
            defonly["damage"]
            == [[860, 776, 529, 529, 579, 579], [851, 769, 524, 524, 574, 574]][i],
            "alternative defense",
        )
        check(
            [row[4:6] for row in base["pool"]] == [row[4:6] for row in defonly["pool"]],
            "defense and Ki isolation",
        )
        for name, h, k in (("minus_one", -1, 0), ("ki_only", 0, -1), ("both", -1, -1)):
            hp, top = profile[0]["limits"]
            r = evaluate(
                vm, bag, profile, key, prior={"current": hp + h, "current_ki": top + k}, count=1
            )
            print(name, r["damage"], r["pool"][-1][6:], flush=True)
            cases.append([name, r])
        chipped, drained, combined = (c[1]["damage"] for c in cases[3:])
        check(
            chipped == combined == [[753, 758], [745, 749]][i] and drained == base["damage"][:2],
            "full health gate",
        )
        check(both["damage"] == (chipped if i else drained), "previous starting resources")
        check(
            [x[1]["pool"][-1][8] > 0 for x in cases] == [bool(i)] * len(cases), "maximum Ki drain"
        )
        out.append([loc, cases])
    write(
        "settlement.json",
        dict(
            scope="Paid Water Sword on two reconstructed targets, unguarded and nonlethal, no Ki break. Separate original channel selection and debit windows. Intervening shield, hazard, status and lethal stages are not replayed. No regen or live observation.",
            key=key,
            columns="hp ki consumed_max loss ki_plus_guard max_loss hp_after ki_after consumed_after".split(),
            rows=out,
        ),
    )
    write("settlement-native.json", vm.receipt())


if __name__ == "__main__":
    main()
