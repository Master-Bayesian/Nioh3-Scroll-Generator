"""Bound critical-life classification and carry it through a real direct weapon contact."""

from itertools import product

from contact_chain import INCOMING, OTHER
from lab import check, p32, write
from machine import ACTOR, BANK, NODE, PACKET, STATE, f, fl, q
from packet_filters import TARGET
from scene_contact import VITAL, arm, init
from scene_direct import direct
from status_factory import permit


def boundary(vm):
    values = []
    for maximum in (0, 1, 10, 99, 100, 101, 1000, 1073, 12114, 100000):
        first = (maximum * 31 + 99) // 100
        for hp in sorted({0, maximum, maximum * 3 // 10, max(first - 1, 0), first}):
            for flag, low_bits, node in (
                (0, 0, True),
                (2, 0, True),
                (4, 0, True),
                (0, 1, True),
                (0, 0, False),
            ):
                life = VITAL + 0x38
                vm.put(life + 8, q(VITAL if node else 0))
                vm.put(ACTOR, bytes([low_bits]))
                vm.put(VITAL + 0x188, p32(flag))
                vm.put(VITAL + 0x50, q(maximum) + q(hp))
                base = vm.run(0x18868C, rcx=life) & 255
                final = vm.run(0x18864C, rcx=life) & 255
                check(base == bool(maximum and 100 * hp // maximum <= 30), "integer life")
                check(final == bool(base and node and not low_bits and flag != 2), "guarded life")
                values.append([maximum, hp, flag, low_bits, node, base, final])
    return values


def main():
    vm = init()
    vm.buffer(VITAL, 0x10000)
    vm.put(VITAL, q(ACTOR))
    vm.put(ACTOR + 0x3A0, q(VITAL))
    permit(vm, 0x18868C)
    permit(vm, 0x18864C)
    original = vm.peek(ACTOR, 8)
    limits = boundary(vm)
    check(len(limits) == 205, "predicate grid")
    baseline = vm.reference
    vm.put(ACTOR, original)

    def setup(vm, code, entry):
        arm(vm, code)
        vm.put(TARGET + 0x40, q(NODE + 0x16280))
        vm.put(NODE + 0x16280, q(TARGET))
        vm.put(TARGET + 0x3A0, q(TARGET))
        vm.put(VITAL + 0x50, q(1000) + q(hp))
        vm.put(TARGET + 0x50, q(100000) + q(defender * 100))
        vm.put(VITAL + 0x188, p32(srcflag))
        vm.put(TARGET + 0x188, p32(dstflag))
        if attack:
            vm.run(0x6FDB28, rcx=STATE, rdx=0x3864, r8=200)
        vm.put(OTHER + 0x204, f(0))
        if defense:
            vm.run(0x6FDB28, rcx=INCOMING, rdx=0x4231, r8=200)
        check(
            vm.fp(BANK + 0x1E8) == fl(attack * 0.2) and vm.fp(OTHER + 0x204) == fl(defense * 0.2),
            "submitted group amounts",
        )

    values = {}
    for hp, defender, srcflag, dstflag, seed, attack, defense in product(
        (310, 309), (310, 309), (0, 2), (0, 2), (0, 1), (0, 1), (0, 1)
    ):
        vm.reference = baseline[:0x288] + bytes([seed]) + baseline[0x289:]
        data = direct(vm, vm.scenes["entries"]["katana-light"], setup)
        z = data["records"][0]
        result = z[-1][4][:3]
        bit = z[4][3] >> 27 & 1
        check(bit == (hp == 309 and not srcflag), "critical bit 27")
        check(
            vm.peek(PACKET + 0x288, 1)[0] == 1 and vm.packet[0x288] == seed, "rebuilt self contact"
        )
        k = hp, defender, srcflag, dstflag, seed, attack, defense
        values[k] = result
    for k, val in values.items():
        hp, defender, srcflag, dstflag, seed, attack, defense = k
        check(val == values[(*k[:4], 1 - seed, attack, defense)], "overwritten initial field")
        if attack:
            base = values[(*k[:-2], 0, defense)]
            check((val[2] > base[2]) == bool(hp == 309 and not srcflag), ("source", k, val, base))
        if defense:
            base = values[(*k[:-1], 0)]
            check(
                (val[2] < base[2]) == bool(defender == 309 and not dstflag),
                ("target", k, val, base),
            )
    sample = [values[309, 309, 0, 0, 1, a, d] for a, d in product((0, 1), repeat=2)]
    check(
        sample == [[573, 108, 681], [459, 86, 545], [683, 129, 812], [547, 103, 650]],
        "critical pair",
    )
    write(
        "critical-life.json",
        dict(
            scope="Independent integer and object controls. Current sword, one direct contact and two independently selected raw groups, each with 200 units. Both values of the prefilled ownership flag resolve to one on this direct attack. Varying owner flags may also affect other paths.",
            thresholds=limits,
            threshold_columns="maximum current flag low_bits linked predicate guarded".split(),
            columns="source_hp_of_1000 target_hp_in_hundreds_of_100000 source_flag target_flag prefilled_288 raw_3864_on raw_4231_on channels".split(),
            sample=sample,
            rows=[[*k, v] for k, v in values.items()],
        ),
    )
    write("critical-life-native.json", vm.receipt())
    print("PASS", len(limits), len(values), sample)


if __name__ == "__main__":
    main()
