"""Use two valid weapon hands to separate live-balance damage from ignition."""

from itertools import product

from curves import by_key, interp
from empire import equip, init, prepare
from ignition import BALANCE, advance, enable, imbue, impact, mount
from lab import check, p32, write
from machine import BANK, f, fl, same
from scene_contact import lookup
from sf_source import bind, capacity, copy, support
from status_factory import permit


def install(vm):
    import unicorn as u

    prepare(vm)
    permit(vm, 0x2311210)
    vm.credit_curve = by_key(vm.ar, True)[0xF25]

    def sample(uc, ip, n, data):
        if ip == 0x2311210:
            vm.bonus.extend([vm.xmm(0), vm.reg_get("edx")])
        else:
            vm.bonus.append(vm.xmm(0))

    for k in (0x2311210, 0x6A065B, 0x6A0660):
        vm.uc.hook_add(u.UC_HOOK_CODE, sample, begin=k, end=k)
    return vm


def attack(vm, key, disabled):
    vm.bonus = []
    row = impact(vm, *lookup(vm, key), coating=True)
    current = row["before"][0]
    if disabled & 1:
        check(not vm.bonus, "disabled reflection")
    else:
        check(vm.bonus[:2] == [current, 6], ("source current", current, vm.bonus))
        expected = fl(interp(vm.credit_curve, int(current), 6) * fl(0.01))
        same(vm.bonus[2], expected, "curve F25")
        same(vm.bonus[3], fl(1.0 + expected), "before modifier combination")
    return [current, vm.bonus, row["payment"], row["output"], row["credited"][0]]


def trial(vm, hand, disabled, progression=1180):
    row = equip(vm, hand, 1, True, cast=True)
    check(row[5] == [6, 1] and row[-1] == "ninja-type-0-none-quick", "two reward gates")
    key = vm.scenes["entries"][row[-1]]["templates"][0]["hit"]
    if disabled & 1:
        vm.put(BANK + 0x6E8, p32(0xFFFFFFFF))
    if disabled & 2:
        vm.put(BANK + 0xDE, b"\0")
    mount(vm, 0.0, True)
    copy(vm, [0, progression] + [0] * 7)
    cap = capacity(vm)[-1]
    imbue(vm, 1, 1.0)
    single = []
    for current in [
        0.0,
        1.0,
        9.0,
        49.0,
        49.5,
        50.0,
        99.0,
        100.0,
        200.0,
        499.75,
        500.0,
        *([501.0, 1000.0, 1179.0, 1180.0, 1679.5, 1680.0] if progression else []),
    ]:
        vm.put(BALANCE, f(current) + f(cap) + bytes(16))
        single.append(attack(vm, key, disabled))
    vm.put(BALANCE, f(cap) + f(cap) + bytes(16))
    steps = []
    for j in range(16):
        if j:
            advance(vm, 12)
        steps.append(attack(vm, key, disabled))
    print(hand, disabled, cap, [s[3][2] for s in single], sum(s[3][2] for s in steps), flush=True)
    return dict(hand=hand, disabled=disabled, cap=cap, single=single, steps=steps)


def main():
    vm = install(bind(support(enable(init()))))
    print("curve", [(x, y[6]) for x, y, *_ in vm.credit_curve], flush=True)
    rows = [
        trial(vm, hand, disabled, source)
        for hand, disabled, source in product(("saber", "tyrant"), range(4), (1180, 0))
    ]
    check(
        [sum(s[3][2] for s in x["steps"]) for x in rows]
        == [11067, 9156, 10550, 9121, 9808, 8480, 8208, 8208] * 2,
        "coexisting totals",
    )
    for left, right in zip(rows[:8], rows[8:], strict=True):
        check(
            left["single"] == right["single"] and left["steps"] == right["steps"], "swapped weapon"
        )
    for j in range(0, 8, 2):
        for high, low in zip(rows[j]["single"][:11], rows[j + 1]["single"], strict=True):
            check(high[:4] == low[:4], "equal balance under different maxima")
            same(low[4], min(high[4], 500.0), "smaller credit ceiling")
    check(
        rows[0]["single"][3][1][1:] == rows[0]["single"][4][1][1:]
        and rows[0]["single"][3][2] != rows[0]["single"][4][2],
        "integer grade lookup and continuous payment",
    )
    write(
        "empire-charge.json",
        dict(
            scope="Generated complementary blades, five fixed armor positions, a fixed earring and the ninja reduction. Coated accepted quick attacks. Mask bits disable AD9C and F019 respectively. Twelve-unit gaps for the 16-hit sequence. Synthetic gauge-only inputs with no extra enemy class credits.",
            columns="current reflection charge damage credited".split(),
            curve=vm.credit_curve,
            rows=rows,
        ),
    )
    write("empire-charge-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
