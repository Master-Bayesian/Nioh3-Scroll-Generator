"""Separate status-object checks, active channel counts and receiver multipliers."""

from ailment_records import TYPES, install, materialize, select
from combat_sets import sources, wear
from curves import interp
from lab import check, write
from machine import BANK, f, fl, same
from scene_contact import init
from status_factory import permit
from target_status import SOURCES, setup, trial

CHANNELLIST = ((), (1,), (9,), (1, 9), (1, 3, 9), (0, 1, 9), (0, 1, 2, 9), (*TYPES, 9))
EXPERIMENTS = ((), (0x37A,), (0x4C,), SOURCES)


def prepare(vm):
    import unicorn as u

    install(setup(vm))
    sources(vm)
    materialize(vm)
    for k in (0x1CB70F8, 0x69A0AC, 0x6FD6F8, 0x6FD834, 0x1892FC, 0x69A0CC):
        permit(vm, k)

    def hook(uc, ip, n, data):
        if ip == 0x69D90C:
            vm.counted = vm.reg_get("eax")
        if ip == 0x69D934:
            vm.by_count = vm.xmm(6)
        if ip == 0x69D85A:
            vm.water_award = vm.fp(vm.reg_get("rax") + 0x358)
        if ip == 0x69D8CB:
            vm.subtotal = vm.xmm(6)

    for k in (0x69D90C, 0x69D934, 0x69D85A, 0x69D8CB):
        vm.uc.hook_add(u.UC_HOOK_CODE, hook, begin=k, end=k)
    return vm


def compare(vm, i, key, preset, channels, enabled=True):
    vm.water_award = None
    vm.counted = None
    vm.by_count = None
    vm.subtotal = None
    realized = select(vm, channels)
    p = trial(vm, key, preset)
    invoked = vm.counted
    if enabled and i == 3:
        check(invoked == realized, ("count read", invoked, realized, preset, channels))
        if invoked:
            value = interp(vm.linear[0x329], invoked, matrix=False)
            same(vm.by_count, fl(1 + value), "count curve")
        else:
            check(vm.by_count is None, "zero count")
    else:
        check(invoked is None and vm.by_count is None, "no count award")
    check(
        (vm.water_award is not None) == (0x37A in preset),
        ("water trigger", i, vm.water_award, preset),
    )
    if vm.water_award is not None:
        same(vm.water_award, vm.fp(BANK + 0x358), "water status value")
    return [
        p[0],
        list(channels),
        enabled,
        realized,
        invoked,
        vm.by_count,
        vm.water_award,
        vm.subtotal,
        p[6],
        p[7],
    ]


def main():
    vm = prepare(init())
    results = {}
    for i in (2, 3):
        proof = wear(vm, i)
        key = proof[-1]
        full = []
        for on in (True, False):
            if not on:
                if i == 2:
                    vm.put(BANK + 0x358, f(0.0))
                else:
                    vm.put(BANK + 0xBC8, b"\0")
            for preset in EXPERIMENTS:
                for channels in CHANNELLIST:
                    z = compare(vm, i, key, preset, channels, on)
                    if preset == SOURCES or channels == (1,):
                        print(i, z[:9], flush=True)
                    full.append(z)
        for z, q0 in zip(full[:32], full[32:], strict=True):
            check(q0[:2] == z[:2], "paired controls")
            changed = (i == 2 and "0x37a" in z[0]) or (i == 3 and z[3] > 0)
            check(z[8][2] > q0[8][2] if changed else z[8] == q0[8], ("ablation", i, z, q0))
        check(wear(vm, i) == proof and compare(vm, i, key, (), ()) == full[0], "independent reset")
        results[str(i)] = dict(owner=proof, rows=full)
    write(
        "target-bonus.json",
        dict(
            scope="Cross of independently selected receiver status objects and declared active ailment records. Counters are input controls, including intentionally inconsistent negatives. A disconnected choice need not be reachable in play. A matching ablation clears only the acquired group field.",
            columns="objects active enabled eligible_count read_count count_factor water_field condition_factor channels raw".split(),
            rows=results,
        ),
    )
    write("target-bonus-native.json", vm.receipt())
    print("PASS", sum(len(x["rows"]) for x in results.values()))


if __name__ == "__main__":
    main()
