"""Verify current scroll route selection and opposite-side hit effects."""

from itertools import product

from attack_packet import pointer, record
from contact_chain import OTHER
from equipment import fixture, initialize, run_scroll
from groups import entries
from lab import check, p16, p32, write
from machine import BANK, MANAGER, PACKET, Lab, f, q
from ownership import emit, enable
from player_packet import BASE, bind, make, release, sample
from stat_builder import build
from status_factory import permit
from unified import CHAIN, ORDER, populate

PATHS = [
    (0, 0, 0),
    (0x5A80, 0x18AF, 0x76C),
    (0xE2E1, 0x432, 0x76D),
    (0xA153, 0x1A00, 0x76E),
    (0xCF2B, 0x8048, 0x76F),
    (0xBA1C, 0xC652, 0x770),
    (0x8BDA, 0x3787, 0x771),
    (0xC21E, 0x8881, 10),
    (0xCB6E, 0x5EAA, 9),
    (0x1FCF, 0xB709, 8),
]
KEYS = (
    0x2F7D,
    0x7247,
    0xF807,
    0x64CE,
    0x38E6,
    0x446F,
    0x855D,
    0xB943,
    0x3CE1,
    0x9976,
    0x344C,
    0x798E,
    0x51A7,
    0x8349,
    0x1E21,
    0x2F3D,
    0x97CD,
    0x5FF5,
    0x2647,
    0x1614,
    0xD579,
    0xB4E8,
    0x23E2,
    0xE9D9,
    0x8B5B,
    0x2BF,
)


def setup(vm):
    bind(vm)
    enable(vm)
    permit(vm, 0x19A780)
    vm.opts = {}
    for key in KEYS:
        vm.run(0x6172AC, rcx=pointer(vm, MANAGER + 0x230), rdx=key)
        vm.opts[hex(key)] = vm.xmm(0)
    for key, group, _ in PATHS[1:]:
        check(vm.effects[key] == group, "alias")


def assemble(vm, index, style=1, n=6, alt=0, scroll=0xD523):
    alias, group, off = PATHS[index]
    lines = [(0xFFFFFFFF, 0), (alias, 1)] if group else []
    gear = {
        (style, 0): fixture(0x39D9 if style else 0x9F24),
        (style, 15): fixture(scroll, 180, 4, 0, lines=lines),
    }
    initialize(vm, gear, style, BASE, held=1)
    build(vm)
    markers = entries(vm, style)
    bankbits = [vm.peek(BANK + j, 1)[0] for _, _, j in PATHS[1:]]
    pop = populate(vm, ORDER[:n])
    attack = make(vm, record(vm, alt << 59))
    vec, changes = emit(vm)
    check(vec == [0, 1 - alt, 1, alt] and pop["count"] == n, ("ownership", vec, pop))
    check(
        markers == ([(group, 1, 0)] if index else [])
        and bankbits == [int(x == index) for x in range(1, 10)],
        ("application", markers, bankbits),
    )
    return [markers, bankbits, attack[:3]]


def mixed():
    return [(CHAIN + 0x12, p16(14)), (CHAIN + 0x20, b"\0"), (PACKET + 0x18, p32(100))]


def observe(vm):
    import unicorn as u

    def at(uc, ip, size, ctx):
        vm.raw_physical = vm.xmm(10)
        vm.raw_elemental = vm.xmm(7)

    vm.uc.hook_add(u.UC_HOOK_CODE, at, begin=0x6A43D0, end=0x6A43D0)


def survey(vm):
    controls = 0
    for style, index, slot, mask, disable, other in product(
        (0, 1), range(1, 10), range(7), (0, 127), (0, 1), (0, 1)
    ):
        key, group, off = PATHS[index]
        lines = [(0xFFFFFFFF, 0)] * 7
        lines[slot] = (key, 1)
        gear = {(style ^ other, 15): fixture(0xE604, 180, 4, 0, lines=lines, mask=mask)}
        initialize(vm, gear, style, BASE, held=1, disable=disable)
        change = run_scroll(vm)
        got = entries(vm, style)
        want = [(group, 1, 0)] if not disable and not other else []
        check(
            got == want and not entries(vm, 1 - style),
            ("line admission", index, slot, mask, style, disable, other, got),
        )
        check(change == ([[0, 0], 0] if other else [[82, 82], 45]), ("scroll value", change, other))
        controls += 1
    return controls


def compare(vm):
    baseline = {}
    out = []
    for style, alternate, source in product((0, 1), range(2), range(10)):
        ref = assemble(vm, source, style, 6, alternate, 0xE604)
        release(vm)
        marks, bits, attack = assemble(vm, source, style, 6, alternate)
        check(ref == [marks, bits, attack], ("scroll transfer", ref, marks, bits, attack))
        for dest, prior in product(range(10), (0.0, 0.6)):
            controls = mixed() + [(BANK + 0x154, f(prior))]
            if dest:
                controls.append((OTHER + PATHS[dest][2], bytes([1])))
            vm.raw_physical = vm.raw_elemental = None
            ret, result, first, _ = sample(vm, *controls)
            check(ret == 2 and first == result and result[2] == sum(result[:2]), "mixed input")
            raw = [vm.raw_physical, vm.raw_elemental]
            check([int(x) for x in raw] == result[:2], ("pre-truncation", raw, result))
            key = style, alternate
            if not (source or dest or prior):
                baseline[key] = [*raw, result[3]]
            if alternate:
                outgoing = 1.30 if source == 3 else 1.0
            else:
                outgoing = 1 + prior + 0.2 * (source == 4)
            incoming = 1.30 if dest == 4 else 1.25 if dest == 9 else 1.0
            ki = (1.20 if alternate and source == 3 else 1.0) * (
                1.15 if dest == 8 else 1.25 if dest == 9 else 1.0
            )
            for expected, actual, rate in zip(
                baseline[key], raw + result[3:4], [outgoing * incoming] * 2 + [ki]
            ):
                check(
                    abs(expected * rate - actual) < 0.001,
                    ("product", style, alternate, source, dest, prior, expected, actual, rate),
                )
            check((0x6A19FE in vm.history) == bool(alternate), "route")
            out.append([style, alternate, source, dest, prior, attack[2], *result[:4], *raw])
        release(vm)
    return out


def breakpoint(vm):
    from packet_filters import TARGET

    out = []
    assemble(vm, 0)
    for dest in (0, 4, 9):
        controls = mixed()
        if dest:
            controls.append((OTHER + PATHS[dest][2], b"\1"))
        ref = sample(vm, *controls)[1][2]
        for life in (ref - 1, ref, ref + 1, 1000, 1200, 1201, 1250, 1500, 2400, 2499):
            ret, result, initial, _ = sample(vm, *controls, (TARGET + 0x50, q(5000) + q(int(life))))
            check(
                result == initial and result[2] == ref and ret == (0 if ref >= life else 2),
                ("survival", dest, ref, life, ret, result),
            )
            out.append([dest, int(life), int(ref), ret])
    release(vm)
    return out


def main():
    vm = Lab()
    setup(vm)
    observe(vm)
    gates = survey(vm)
    print("gates", gates, flush=True)
    pool = compare(vm)
    print("pool", len(pool), flush=True)
    cut = breakpoint(vm)
    print("cut", cut[:6], flush=True)
    write(
        "scroll-paths.json",
        dict(
            scope="Line-index controls on E604, then nine synthetic single-path active D523 scrolls at index one with matching target-side flag control. Original owner writer, ownership block and scripted physical + elemental input. Default target without survival prevention. No legality claim.",
            columns="style replacement sender receiver prior attack physical elemental total ki raw_physical raw_elemental".split(),
            paths=[[i, hex(k), hex(g), hex(off)] for i, (k, g, off) in enumerate(PATHS)],
            probes=gates,
            options=vm.opts,
            rows=pool,
            life_columns="receiver current_hp nominal exit".split(),
            life=cut,
        ),
    )
    write("scroll-paths-native.json", vm.receipt())


if __name__ == "__main__":
    main()
