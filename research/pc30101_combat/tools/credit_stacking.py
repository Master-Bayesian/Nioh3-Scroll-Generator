"""Held weapon grades, accessory contributions, duplicate bonuses and the skill capacity term."""

from credit_gear import expected_grade, grade, records, select
from ignition import enable, mount
from ignition_set import INVENTORY, REN, WATER, init, sources, wear
from lab import check, write
from machine import ACTOR
from passive_skills import collect, setskill
from sf_source import bind, capacity, copy, support


def skill(vm, enabled=1):
    vm.put(ACTOR + 0x590, vm.peek(INVENTORY, 0x1EE8))
    setskill(vm, 0xC4EE, enabled=enabled)
    vm.submission = collect(vm, 1)
    check(vm.submission == ([(0x54FE, 5, 0)] if enabled else []), "skill contribution")


def choose(vm, code, picks):
    active, accessory, *rest = picks
    owner = int(vm.weapon_info[code]["item"], 16)
    vm.rolled[owner] = vm.primary[owner][active]
    vm.resentment[9] = vm.variants[9][accessory]
    select(vm, rest)
    return expected_grade(rest, active, accessory)


def candidates():
    for j in (1, 2, 3):
        for mask in range(32):
            yield [j if mask & (1 << n) else 0 for n in range(5)] + [j]


def main():
    vm = bind(support(enable(init())))
    sources(vm)
    records(vm)
    rows = []
    enabled = []
    for name in (WATER, REN):
        code = vm.scenes["entries"][name]["templates"][0]["hit"].split("/")[0]
        for picks in candidates():
            expected = choose(vm, code, picks)
            label = wear(vm, code, cast=False)
            check(label[1] and grade(vm) == expected, ("held", picks, expected, grade(vm)))
            rows.append([name, picks, grade(vm), *label[-3:]])
        choose(vm, code, [0] * 6)
        for on in (0, 1, 0):
            label = wear(vm, code, collect_more=lambda vm: skill(vm, on))
            mount(vm, 1000.0, True)
            copy(vm, [0, 1180] + [0] * 7)
            c = capacity(vm)
            print(name, on, vm.submission, c, flush=True)
            check(
                c == [on * 5, 1180, 1000.0, 1000.0, 1000.0, 1680.0 + on * 50],
                "skill and progression",
            )
            enabled.append([name, on, vm.submission, c])
    write(
        "credit-stacking.json",
        dict(
            scope="Controlled learned rank and raw item selections. The active weapon, accessory and three armor pieces vary independently. The spare blade always carries the matched grade.",
            columns="selector choices grades attack ki inventory".split(),
            slot_order=[0, 9, 4, 6, 8, 1],
            rows=rows,
            skill=enabled,
        ),
    )
    write("credit-stacking-native.json", vm.receipt())
    print("PASS", len(rows), len(enabled))


if __name__ == "__main__":
    main()
