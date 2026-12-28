"""Replay the same target association, coating, timing and guard schedule on three full sets."""

from channel_contact import (
    TARGET,
    H,
    advance_target,
    clear_receiver,
    describe,
    imbue,
    init,
    receiver,
    register,
    settle,
    setup_peer,
    toggle,
)
from channel_mix import display
from combat_stacks import (
    Agent,
    advance,
    grant,
    guard,
    incoming,
    lookup,
    notice,
    observe,
    owner,
    strike,
)
from combat_stacks import tick as player_tick
from event_trigger import H as SOURCE
from lab import check, u16, write
from machine import q
from received import extract
from status_factory import pointer
from status_insert import walk
from training_targets import create


def tick(vm, dt=0.0):
    with display(vm):
        return player_tick(vm, dt)


def level(vm):
    data = observe(vm)
    check(len(data) <= 1, "independent pieces")
    return data[0][4] if data else 0


def same_window(vm, profile, i, gap, guarded, water=True, n=17):
    clear_receiver(vm)
    proof = owner(vm, i, peer=False, elapsed=999.0)
    setup_peer(vm)
    toggle(vm, True)
    if water:
        imbue(vm, 1, 1.0)
    receiver(vm, profile)
    vm.put(H, q(TARGET))
    key = proof[-1]
    where = lookup(vm, key)
    timeline = []
    history = []
    for j in range(n):
        before = level(vm)
        if j:
            tick(vm, float(gap - 8 if guarded else gap))
            advance(vm, float(gap - 8 if guarded else gap))
            for _ in range(gap - 8 if guarded else gap):
                advance_target(vm, 1.0)
        if guarded:
            if level(vm):
                incoming(vm, i, 1)
            delay = guard(vm)
            advance(vm, 8.0)
            tick(vm, 8.0)
            if j:
                for _ in range(8):
                    advance_target(vm, 1.0)
        else:
            delay = None
        held = pointer(vm, SOURCE + 0x398)
        raw = level(vm)
        active = [
            [
                hex(k),
                hex(u16(vm.peek(ptr + 0x74, 2))),
                vm.fp(ptr + 0x20),
                bool(vm.peek(ptr + 0x15, 1)[0] & 8),
            ]
            for k, ptr in walk(vm, SOURCE)
        ]
        history.append(active)
        channel = describe(vm)
        stacks = []

        def callback(vm, res):
            notice(vm)
            notified = level(vm)
            deposit = settle(vm)
            grant(vm)
            stacks.append([notified, deposit[:4], level(vm)])

        result = strike(vm, *where, settle=callback)[4]
        tick(vm)
        after = advance_target(vm, 0.0)[-1]
        check(len(stacks) == 1, "strike count")
        check(bool(result[5]) == bool(held) and stacks[0][1][1] == result[5], "coating")
        timeline.append(
            [
                j + 1,
                before,
                raw,
                channel[0],
                channel[2],
                bool(held),
                result[:3],
                delay,
                vm.fp(Agent + 0xED4),
                *stacks[0],
                level(vm),
                after[0],
                after[2],
            ]
        )
    total = sum(step[6][2] for step in timeline)
    return dict(build=proof, score=int(total), steps=timeline, actors=history)


def main():
    vm = register(init())
    stage = create()
    p = extract(stage, (741, 4), 565)
    rows = []
    signatures = {}
    for loc, level in [((741, 4), 565), ((34, 40), 0)]:
        p = extract(stage, loc, level)
        for gap, deflect, water in (
            (15, False, True),
            (15, True, True),
            (90, False, True),
            (15, False, False),
            (15, True, False),
            (90, False, False),
        ):
            result = [same_window(vm, p, i, gap, deflect, water) for i in range(3)]
            for i, test in enumerate(result):
                proof = test["build"]
                check(proof == signatures.setdefault(i, proof), "same identity in every case")
                check(proof[4] == 2613 and proof[-1] == "0x600000184/25036/0", "same primary")
                check(
                    len(test["steps"]) == 17 and all(not z[5] or water for z in test["steps"]),
                    "admitted inputs",
                )
            totals = [x["score"] for x in result]
            winners = [i for i, v in enumerate(totals) if v == max(totals)]
            print(loc, gap, deflect, water, totals, winners, flush=True)
            rows.append(
                dict(
                    loc=loc,
                    training=level,
                    spacing=gap,
                    deflect=deflect,
                    water=water,
                    ranking=winners,
                    totals=totals,
                    runs=result,
                )
            )
    check(len({t[6] for t in signatures.values()}) == 3, "three complete builds")
    write(
        "grace-routes.json",
        dict(
            scope="Same assigned target mark, 17 isolated admitted quick strikes and 0 or 1 water command. Receiver uses single-unit ticks. Owner uses selected event gaps. Guard trials enter an already eligible branch eight time units before each strike. No animation, HP or Ki stop.",
            steps="ordinal previous_rank prehit_rank receiver_mode buildup held packet guard_delay elapsed notice deposit grant settled_rank new_mode new_buildup".split(),
            actors="key source remaining suppressed".split(),
            rows=rows,
        ),
    )
    write("grace-routes-native.json", vm.receipt())
    write("grace-routes-placement-native.json", stage.receipt())
    print("PASS")


if __name__ == "__main__":
    main()
