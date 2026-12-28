"""Resolve commands 10233 and 10234 through the native update bits and the active status map."""

from collections import Counter
from itertools import product

from familiar_cast import begin, cast
from familiar_status import CTRL, LINK, SHOTS
from lab import check, digest, p32, u16, u32, write
from machine import ACTOR, STACK, Lab, q
from motion_index import event_slots, split_action, split_binding, trigger_slots
from status_domain import MEM
from status_factory import permit, pointer
from status_source import walk

CMD = 0x4250A000
FLAGS = CTRL + 0x1060


def resources():
    bank, global_ids, binding, _ = split_binding()
    g = global_ids["0x6832"]
    check((g["index"], g["rows"], g["width"]) == (384, 630, 208), "global events")
    blob = bank[384]
    codes = {
        10000 + i: blob[i * 208 : (i + 1) * 208]
        for i in range(630)
        if u16(blob, i * 208 + 84) in (201, 202)
    }
    check(list(codes) == [10233, 10234], "global routing")
    check(
        [n for n, (a, b) in enumerate(zip(*codes.values(), strict=True)) if a != b] == [84],
        "global difference",
    )
    all_count = 0
    selected = []
    for token, (meta, _, entry) in binding.items():
        check(
            all(u16(b, 84) not in (201, 202) for b in entry.records(5)), ("local override", token)
        )
        actions, _ = split_action(entry)
        all_count += len(actions)
        for j, (p, direct, ext, _, _, _, action) in enumerate(actions):
            timed = [[s, k, t, a] for s, k, t, a in event_slots(p, ext) if k in codes]
            onhit = [v for h in direct for v in trigger_slots(h) if v[1] in codes]
            check(not onhit, ("contact gate", token, j))
            if timed:
                selected.append(
                    [
                        entry.index,
                        j,
                        action,
                        meta["token"],
                        len(direct),
                        hex(u32(p, 220)),
                        int(bool(p[5] & 2)),
                        timed,
                    ]
                )
            if (entry.index, j) == (126, 224):
                check(
                    action == 25154 and p[5] & 2 and direct and not timed, "property without event"
                )
    freq = Counter(v[1] for r in selected for v in r[-1])
    twice = [v for v in selected if len(v[-1]) == 2]
    print(
        "refs",
        all_count,
        len(selected),
        len(twice),
        freq,
        Counter(r[5] for r in selected).most_common(3),
        sum(not r[4] for r in selected),
        flush=True,
    )
    check(
        (all_count, len(selected), len(twice), freq) == (12210, 366, 8, {10233: 329, 10234: 45}),
        "command counts",
    )
    check(
        all(r[5] == "0xffffffff" for r in selected) and sum(not r[4] for r in selected) == 15,
        "timing summary",
    )
    check([r[:3] for r in selected if not r[6]] == [[556, 157, 25152]], "event without property")
    return codes, selected


def bind(vm):
    begin(vm)
    for addr in (
        0x819740,
        0x2310EA4,
        0x230CD6C,
        0x24F498,
        0x7E53EC,
        0x356014,
        0x23246B8,
        0x9FD2D0,
        0x3DCBE4,
    ):
        permit(vm, addr)
    for a, b in ((0x3E7122, 0x3E7169), (0x3E77D4, 0x3E77E8), (0x3EB54C, 0x3EB560)):
        vm.allow(a, b, "command dispatch")
    vm.buffer(0x3EEF8C, 490 * 4)
    vm.put(0x3EEF8C, vm.image.at(0x3EEF8C, 490 * 4))
    for i, v in ((201, 0x3EB54C), (202, 0x3EB556)):
        check(vm.val(0x3EEF8C + 4 * i) == v, "dispatch")
    cast(vm, 1985)
    obj = walk(vm)[0][1]
    vm.put(MEM + 0x398, q(0))
    for off in (0x3A0, 0x3B0):
        h = CMD + off * 4
        vm.put(h, q(h))
        vm.put(MEM + off, q(h))
    vm.put(ACTOR + 0x3B0, q(LINK))
    vm.put(LINK + 8, q(0))
    check(pointer(vm, CTRL + 0xE0) == ACTOR, "controller owner")
    print("status bits", hex(pointer(vm, MEM + 8)), flush=True)
    return obj


def dispatch(vm, row, active=1):
    vm.put(CMD, row)
    vm.run(0x3E7122, 0x3E71A9, r14=CTRL, rbp=STACK, rsi=active, frame={0x78: q(CMD)})
    key = u16(row, 84)
    check((0x3EB54C if key == 201 else 0x3EB556) in vm.history, "command arm")
    return vm.val(FLAGS)


def tick(vm, obj):
    vm.run(0x3DD16F, 0x3DD1DE, rsi=CTRL)
    check(vm.val(FLAGS) == 0, "bits clear")
    return [
        int(0x23246B8 in vm.history),
        int(0x2321650 in vm.history),
        vm.val(obj + 0x108),
        vm.val(obj + 0x10C),
    ]


def main():
    vm = Lab()
    obj = bind(vm)
    codes, allrows = resources()
    outcomes = []
    for mask, enabled, sequence in product(
        range(16), (0, 1), ((10233,), (10234,), (10233, 10233), (10233, 10234), (10234, 10233))
    ):
        for grouped in (0, 1):
            vm.put(FLAGS, q(0))
            vm.put(MEM + 8, q(0x1E + (enabled << 37)))
            vm.put(obj + 0x108, q(0))
            for j in range(4):
                vm.put(obj + 0xA8 + 24 * j, q(SHOTS + j * 0x1000 if mask >> j & 1 else 0))
            steps = []
            count = 0
            cursor = 0
            prior = 0
            for j, k in enumerate(sequence):
                bits = dispatch(vm, codes[k])
                prior |= 1 << (k - 10233 + 9)
                check(bits == prior, ("queued", bits, prior))
                result = None
                if not grouped or j == len(sequence) - 1:
                    result = tick(vm, obj)
                    if enabled:
                        target = next((i for i in range(cursor, 4) if mask >> i & 1), None)
                        cursor = 4 if target is None else target + 1
                        count += int(target is not None)
                    check(
                        result == [enabled, enabled, cursor, count],
                        (sequence, mask, enabled, result),
                    )
                    prior = 0
                steps.append([bits, result])
            outcomes.append([mask, enabled, list(sequence), grouped, steps])
    check(dispatch(vm, codes[10233]) == 512 and not dispatch(vm, codes[10233], 0), "setter control")
    states = []
    for mask in range(16):
        vm.put(MEM + 8, q(0x1E))
        vm.put(obj + 0x14, p32(3))
        from machine import f

        vm.put(obj + 0x20, f(1800.0) * 2)
        for j in range(4):
            vm.put(obj + 0xA8 + 24 * j, q(SHOTS + j * 0x1000 if mask >> j & 1 else 0))
        count = vm.run(0x2310EA4, rcx=obj)
        check(count == mask.bit_count(), "occupied")
        vm.run(0x231C800, rcx=obj, rdx=MEM)
        enabled = (pointer(vm, MEM + 8) >> 37) & 1
        check(
            enabled == bool(mask)
            and vm.fp(obj + 0x20) == (1800 if mask else 0)
            and bool(vm.val(obj + 0x14) & 1) == bool(mask),
            "active map",
        )
        states.append([mask, count, enabled, vm.fp(obj + 0x20)])
    print("trials", len(outcomes), states[:3], flush=True)
    from motion_index import compact

    compact(
        "familiar-actions",
        dict(
            columns="member index action token direct_count skill_field bit41 commands".split(),
            actions=allrows,
        ),
    )
    write(
        "familiar-trigger.json",
        dict(
            scope="Timed command definitions and a controlled controller drain. No geometry, animation clock or mandatory hits. Absent aim controller after status lookup.",
            definitions=[[k, u16(r, 84), digest(r)] for k, r in codes.items()],
            activation=states,
            actions=len(allrows),
            no_direct=sum(not r[4] for r in allrows),
            no_bit=[r for r in allrows if not r[6]],
            pairs=[r for r in allrows if len(r[-1]) == 2],
            columns="mask active sequence together steps".split(),
            step="flags drain".split(),
            drain="entered reached cursor count".split(),
            rows=outcomes,
        ),
    )
    write("familiar-trigger-native.json", vm.receipt())


if __name__ == "__main__":
    main()
