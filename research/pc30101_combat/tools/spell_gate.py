"""Replay actor-side use permission with emphasis on the current hand's familiarity."""

from event_trigger import H, tick, walk
from lab import check, p32, u16, write
from peak_commands import details
from scene_contact import VITAL
from spell_catalog import PROBES, SUPPLIES
from spell_trigger import CASTS, activate, damage, gate, init_cast, load, owner, ready


def primary(vm):
    return vm.run(0xABB5C0, rcx=VITAL + 0x590)


def main():
    vm = init_cast()
    proof, hit = owner(vm, 0)
    check(vm.cfg[0xCA71] == 300.0, "familiarity gate parameter")
    w = primary(vm)
    check(
        w == VITAL + 0x590 and u16(vm.peek(w, 2)) == 0x4BF7 and vm.val(w + 0x14) == 0,
        "generated fresh weapon",
    )
    base_flags = vm.val(w + 0x18)
    base_id = vm.peek(w, 2)
    gates = []
    for raw in (0, 299, 300, 301, 29900, 29999, 30000, 30001, 39900, 99900):
        for state in ("valid", "suppressed", "empty"):
            vm.put(w + 0x14, p32(raw))
            vm.put(w, bytes(2) if state == "empty" else base_id)
            vm.put(w + 0x18, p32(base_flags | (0x800000 if state == "suppressed" else 0)))
            active = vm.run(0x348B00, rcx=w)
            check(active == (0 if state == "suppressed" else raw), "effective familiarity")
            got = [gate(vm, k) for k in (0xD138, 0x6548)]
            check(
                got == [int(state == "valid" and raw // 100 >= 300)] * 2,
                ("eligibility", raw, state, got),
            )
            gates.append([raw, state, active, *got])
    print("thresholds", len(gates), flush=True)
    comparison = []
    for x in (0, 29999, 30000, 30001, 60000, 99900):
        proof, hit = owner(vm, 0, familiarity=x)
        w = primary(vm)
        check(vm.val(w + 0x14) == x, "owner hand")
        load(vm, [CASTS[2]])
        before = damage(vm, hit)
        perms = [[hex(k), gate(vm, k)] for k in PROBES + SUPPLIES]
        check(
            all(v == int(k not in ("0xd138", "0x6548") or x >= 30000) for k, v in perms),
            ("permissions", x, perms),
        )
        row = [x, proof[2], before, perms]
        if x >= 30000:
            check(activate(vm, 0xD138) == 1, "ordinary consumption")
            ready(vm)
            live = details(vm)
            after = damage(vm, hit)
            check(
                vm.val(w + 0x14) == x and [r[0] for r in live] == ["0x102", "0x17d", "0x1ac"],
                "live weapon and bonuses",
            )
            tick(vm, 5000.0)
            check(all(r[3] == 0 for r in details(vm)), "depleted timer")
            tick(vm, 1.0)
            tick(vm, 1.0)
            check(not walk(vm, H), "status removed")
            done = vm.val(w + 0x14)
            idle = damage(vm, hit)
            row.extend([live, after, done, idle])
            check(before == idle and done == x, "limited owner after removal")
        comparison.append(row)
        print("cast", x, proof[2], before, row[5:] if len(row) > 4 else None, flush=True)
    write(
        "spell-gate.json",
        dict(
            scope="A81280 on the current local owner, mode overrides absent. Gated spell cast uses the prepared D138 core after donor registration. New familiarity is applied before rebuilding the status owner. Local removal observes the equipped copy, with no world, swap or persistence callbacks.",
            threshold=vm.cfg[0xCA71],
            columns="raw control effective d138 6548".split(),
            gates=gates,
            actor_columns="raw attack before permissions active after raw_after_cleanup idle".split(),
            actors=comparison,
        ),
    )
    write("spell-gate-native.json", vm.receipt())
    print("PASS", len(gates), len(comparison))


if __name__ == "__main__":
    main()
