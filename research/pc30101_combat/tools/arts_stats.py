"""Build each raw fifth-attribute row before forming the Arts packet."""

from curves import interp
from lab import check, p32, u16, write
from machine import ACTOR, BANK, PACKET, STATE, Lab, q
from passive_skills import setskill
from polish import arm, begin, commit, configure, make, release
from stat_builder import BASE, build, initialize


def main():
    vm = Lab()
    configure(vm)
    arm(vm)
    raw_table = vm.ar.rows(455, 32, 1000)
    p, h = vm.sk[295][:2]
    out = []
    for n in range(1, 1000):
        vm.put(ACTOR + 0x3B0, q(0))
        vm.put(ACTOR + 0xAB94, p32(0xFFFFFFFF))
        setskill(vm, None)
        stats = BASE.copy()
        stats[4] = n
        initialize(vm, {}, 0, stats=stats)
        build(vm)
        begin(vm, False, 1)
        a = commit(vm, p, h[0])
        check(a["constructed"] == 1 and a["active"] and not a["keys"], ("start", n))
        make(vm, h[0])
        raw = u16(raw_table[n], 16)
        actual = vm.val(STATE + 0x1BC)
        x = interp(vm.arts_curve, actual, matrix=False)
        result = vm.fp(PACKET + 0x178)
        check(
            actual == raw and abs(result - (x - 1 + 0.1)) < 5e-7,
            ("curve", n, raw, actual, x, result),
        )
        check(
            vm.fp(BANK + 0x8C4) == 0 and vm.peek(PACKET + 0x136, 2) == p[0xDC:0xDE],
            "neutral duration and Iai",
        )
        release(vm)
        out.append([n, raw, x, result])
        if n in (1, 5, 10, 50, 88, 100, 130, 150, 180, 199, 200) or n % 100 == 99:
            print("arts_base", out[-1], flush=True)
    write(
        "arts-stats.json",
        dict(
            columns=["raw", "stat_1bc", "curve_EACD", "initial_arts"],
            rows=out,
            abscissae=vm.arts_curve,
            scope="Empty equipment, fifth input varied independently, full builder and first packet. Deliberately includes out-of-range raw inputs.",
        ),
    )


if __name__ == "__main__":
    main()
