"""Evaluate phase-bound contacts in original selector order on a current weapon owner."""

from collections import defaultdict

from ki_debit import seed
from lab import check, digest, u16, write
from machine import ACTOR, STATE, fl
from scene_contact import INVENTORY, VITAL, arm, init, lookup, natural, strike
from sustain_profile import PLANS
from sustain_runs import Hold, seal
from water_loadout import KI


def bind(vm):
    scenes = {}
    for key, entry in vm.scenes["entries"].items():
        if entry["mode"]["kind"] in ("fixed_contacts", "held_water_sword"):
            continue
        by_action = defaultdict(list)
        for t in entry["templates"]:
            check(
                t["packet"]["kind"] == "prepared_actor"
                and t["landed"]
                and t["scored"]
                and t["guard"],
                "admitted contact",
            )
            code, number, _ = t["hit"].split("/")
            by_action[int(number)].append(t)
        matched = [
            k
            for k, (suffix, a, b, style) in PLANS.items()
            if code == hex(6 << 32 | suffix) and a <= min(by_action) <= max(by_action) <= b
        ]
        check(len(matched) == 1 and matched[0] not in scenes, ("held family", key, matched))
        scenes[matched[0]] = key, code, by_action
    check(set(PLANS) == set(scenes), "all non-water families")
    return scenes


def score(vm, name, link, *, at_entry=False, initial=None, configure=None, setup=None):
    key, code, groups = link
    if setup is None:
        arm(vm, code)
    else:
        setup(vm, code)
    if configure:
        configure(vm, name)
    _, a, b, style = PLANS[name]
    check(vm.val(ACTOR + 0x2C) == style, "style")
    check(all(len(vm.cast_ids[x]) == 1 for x in range(a, b + 1)), "action occurrence")
    rows = {x: vm.cast_rows[vm.cast_ids[x][0]] for x in range(a, b + 1)}
    maximum = vm.val(STATE + 0x1C)
    if initial is not None:
        check(initial <= maximum and initial > 0, "starting Ki")
        seed(vm, initial, maximum, pool=KI)
    start = vm.fp(KI + 0x14)
    total = 0.0
    contacts = []
    transitions = []

    def enter(k, r):
        move = natural(vm, r[0], vm.prior, vm.kind, VITAL)
        vm.prior = r[0]
        transitions.append((k, move))

    def contact(k, j, r):
        nonlocal total
        t = groups[k][j]
        key, move = transitions[-1]
        matched, h = lookup(vm, t["hit"])
        check(matched[0] == r[0] and key == k and len(groups[k]) > j, "same phase")
        before = vm.peek(KI, 0x60)
        z = strike(vm, r, h, move=move)
        check(vm.peek(KI, 0x60) == before, "score must not mutate payment")
        channels = [int(v) for v in z[4][:3]]
        check(channels[2] == sum(channels[:2]) and channels[2] >= 0, "damage split")
        total = fl(total + channels[2])
        contacts.append(
            [
                len(transitions) - 1,
                j,
                t["id"],
                t["hit"],
                u16(h, 8),
                vm.fp(KI + 0x14),
                channels,
                total,
            ]
        )

    trace = Hold(vm, name, rows, owner=VITAL, contact=contact, enter=enter, at_entry=at_entry).run()
    expanded = [
        (i, j, t["id"])
        for i, phase in enumerate(trace.phases)
        for j, t in enumerate(groups.get(phase[0], []))
    ]
    check(
        expanded == [tuple(r[:3]) for r in contacts] and len(trace.hits) == len(contacts),
        "event order and multiplicity",
    )
    check(start == (initial if initial is not None else maximum), "initial Ki")
    return dict(
        selector=key,
        source=code,
        weapon=vm.weapon_info[code]["item"],
        attack=vm.val(STATE + 0x24),
        inventory=digest(vm.peek(INVENTORY, 0x1EE8)),
        maximum=maximum,
        start=start,
        ending=trace.current,
        debits=len(trace.trace),
        trace=seal(trace.trace),
        phases=trace.phases,
        contacts=contacts,
        total=total,
        at_entry=at_entry,
    )


GOLD = (
    (14, 6470),
    (44, 7433),
    (44, 6202),
    (12, 7260),
    (10, 2996),
    (11, 14348),
    (11, 14237),
    (30, 7886),
    (50, 10175),
    (13, 4794),
    (15, 6846),
)


def main():
    vm = init()
    mapped = bind(vm)
    out = {}
    for name, gold in zip(PLANS, GOLD, strict=True):
        print("start", name, flush=True)
        t = score(vm, name, mapped[name])
        check((len(t["contacts"]), t["total"]) == gold, ("rebuilt selector", name))
        early = score(vm, name, mapped[name], at_entry=True)
        low = score(vm, name, mapped[name], initial=1)
        check(
            t["trace"] == early["trace"] and t["phases"] == early["phases"],
            "same admission and payments",
        )
        check(
            [r[2] for r in t["contacts"]] == [r[2] for r in early["contacts"]],
            "same ordered groups",
        )
        check(
            low["start"] == 1 and low["ending"] <= 0 and len(low["contacts"]) <= gold[0],
            "last accepted phase",
        )
        out[name] = dict(full=t, entry=early, last=low)
        print(
            name,
            t["start"],
            t["debits"],
            len(t["contacts"]),
            t["total"],
            early["total"],
            len(low["contacts"]),
            low["total"],
            flush=True,
        )
    for name in reversed(tuple(PLANS)):
        check(score(vm, name, mapped[name]) == out[name]["full"], ("reordered owners", name))
    check(
        [r[3].split("/")[-1] for r in out["uzushio"]["full"]["contacts"][:3]] == ["2", "2", "3"],
        "intentional repeat",
    )
    check(
        [r[3].split("/")[-1] for r in out["soryu"]["full"]["contacts"][1:4]] == ["5", "2", "11"],
        "nonascending slots",
    )
    write(
        "held-scores.json",
        dict(
            scope="Current weapon owner with one generated primary. Historical phase lengths and admitted template groups. AAD multiplicity is preserved. Two bracketing placements score after the phase payments and immediately before its incoming payments. They are sensitivity tests, not clock or collision observations. Zero regeneration, no peak assumptions.",
            phase_columns="action start stop balance base duration latched bonus outgoing_ticks rate final templates".split(),
            contact_columns="phase ordinal template_id hit row_tick current_ki channels running_total".split(),
            repeated_in_reverse=11,
            rows=out,
        ),
    )
    write("held-scores-native.json", vm.receipt())
    print("PASS", len(out), sum(len(r["full"]["contacts"]) for r in out.values()))


if __name__ == "__main__":
    main()
