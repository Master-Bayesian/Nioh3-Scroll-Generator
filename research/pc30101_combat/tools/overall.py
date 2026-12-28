"""Current contact vectors and finite-domain scoring under the previous comparison policy."""

import sys
from time import monotonic

from lab import check, write
from machine import STATE
from scene_contact import bind, context, inventory_bridge
from scene_direct import direct
from scene_weapons import load_record
from stock import lab, make, pieces
from stock_scores import witnesses

NAMES = ("katana-mid-sword-ki-current", "katana-light", "katana-mid-strong-current")


def init():
    vm = inventory_bridge(lab())
    vm.budget = load_record("reset-points")
    vm.stock = pieces()
    vm.bagproof = witnesses(vm.stock)
    return vm


def current(vm, code, entry):
    a, m, p = vm.choice
    check(code == "0x600000184" and len(entry["templates"]) == 1, "selected single")
    plan = make(vm, vm.stock, m, p, a, held=1)
    evidence = vm.bagproof[vm.choice]
    check(
        plan["refs"] == evidence[0]
        and plan["payload"] == evidence[1]
        and sorted(plan["keys"]) == sorted(evidence[2]),
        "inventory binding",
    )
    bind(vm, vm.resources[code][2], 0)
    vm.kind = int(vm.weapon_info[code]["token"], 16)
    vm.transition_kind = vm.kind
    vm.code = code
    context(vm, True, 0.0, False, first=True)


def vector(vm, key):
    vm.choice = key
    hits = []
    panels = set()
    for name in NAMES:
        x = direct(vm, vm.scenes["entries"][name], setup=current)
        check(not x["projectiles"] and len(x["records"]) == 1, "complete single")
        j, k, slot, raw, p, z = x["records"][0]
        panels.add((vm.val(STATE + 0x18), vm.val(STATE + 0x1C), x["attack"], x["inventory"]))
        check(x["subtotal"] == z[4][2] > 0 and j == 0, "total")
        hits.append(list(z[4][:3]))
    check(len(panels) == 1, "stable panel")
    hp, ki, attack, items = panels.pop()
    return [*key, vm.bagproof[key][1], hp, ki, attack, [h[2] for h in hits], hits]


def run(smoke):
    start = monotonic()
    vm = init()
    rows = []
    sample = [(0, 0, 0), (0, 31, 1), (1, 31, 1), (1, 16, 2), (0, 0, 0)]
    for key in sample if smoke else sorted(vm.bagproof):
        r = vector(vm, key)
        rows.append(r)
        if smoke or len(rows) % 32 == 0:
            print(key, r[4:], round(monotonic() - start, 2), flush=True)
    if smoke:
        check(rows[0] == rows[-1], "repeat")
        return
    by_choice = {tuple(r[:3]): r for r in rows}
    for key in reversed(sample[1:]):
        check(vector(vm, key) == by_choice[key], "repeat after switching")
    check(len(rows) == len(by_choice) == 384, "full stock")
    write(
        "overall-contacts.json",
        dict(
            scope="Three separate neutral starts with the first katana held on the same projected bag. One landed hit apiece. No added buffs, receiver depletion or route inference.",
            names=NAMES,
            columns="allocation mask pair projection hp ki attack scores channels".split(),
            rows=rows,
        ),
    )
    write("overall-contacts-native.json", vm.receipt())


if __name__ == "__main__":
    run("smoke" in sys.argv)
