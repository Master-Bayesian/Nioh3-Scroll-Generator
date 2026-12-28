"""Replay replenishment, including the conditional source callback and its inventory cap."""

from event_trigger import tick
from lab import check, p32, u16, write
from machine import ACTOR, PACKET, STACK, fl, q, same
from prepared_rebuild import PREP
from scene_weapons import load_record
from spell_trigger import (
    CASTS,
    activate,
    damage,
    gate,
    init_cast,
    load,
    notice,
    owner,
    ready,
    review,
)
from status_factory import mirror, pointer


def install(vm):
    tables = {
        int(r[0], 16): int(r[1], 16)
        for r in load_record("status-construction")["rows"]
        if r[1].startswith("0x")
    }
    for k in (0x312, 0x347, 0x17D, 0x102, 0x2BF, 0x1D2, 0x32B):
        mirror(vm, tables[k], 0xA0)
    check(
        all(
            pointer(vm, tables[k] + 0xA0) == 0x2319328
            and pointer(vm, tables[k] + 0xE0) == 0x2316824
            for k in (0x1AC, 0x4E)
        ),
        "two replenishment slots",
    )
    vm.constant(0x4900010, q(0), "no optional deferred-contact service")
    vm.allow(0x9324CC, 0x93299B, "entry through source handler")
    return vm


def settle(vm, p, key, *, mode="normal"):
    a = pointer(vm, PACKET + 0x190)
    check(a and pointer(vm, PACKET + 0x198) == ACTOR, "committed owner")
    motion = int.from_bytes(vm.peek(a + 0x10, 2), "little", signed=True)
    if mode == "ineligible":
        vm.put(PACKET + 0x288, b"\0")
    if mode == "type":
        vm.put(PACKET + 0x148, p32(0x3C2E))
    if mode == "blocked":
        vm.put(PACKET + 0x2AE, b"\1")
    if mode == "zero":
        vm.put(a + 0x10, bytes(2))
    kind = vm.val(PACKET + 0x148)
    allowed = vm.peek(PACKET + 0x288, 1)[0]
    flags = list(vm.peek(PACKET + 0x2AE, 2))
    check(flags == [int(mode == "blocked"), 0], "ordinary guard flags")
    before = vm.fp(p + 0xB0)
    goal = vm.fp(p + 0xB4)
    done = vm.peek(p + 0xB8, 1)[0]
    old = vm.val(PREP + 4)
    vm.run(
        0x9324CC,
        0x93C193 if flags[0] else 0x93299B,
        stack=STACK - 8,
        stop_sp_delta=-0x1628,
        rcx=PACKET,
        limit=300000,
    )
    if mode == "zero":
        vm.put(a + 0x10, motion.to_bytes(2, "little", signed=True))
        motion = 0
    check(
        (0x582118 in vm.history) == (not flags[0]) and (0x2319328 in vm.history) == (not flags[0]),
        "ordinary callback",
    )
    gain = fl(fl(fl(motion) * fl(0.01)) * 500)
    if kind == 0x3C2E:
        gain = fl(gain * vm.cfg[0x3DF8])
    inc = gain if not done and allowed and not flags[0] else 0.0
    new = min(goal, fl(before + inc))
    same(vm.fp(p + 0xB0), new, "contact progress")
    reached = new >= goal and not done
    check(
        (0x231FE70 in vm.history) == reached and (0x250A880 in vm.history) == reached,
        "one refund path",
    )
    count = vm.val(PREP + 4)
    spent = vm.peek(p + 0xB8, 1)[0]
    check(spent == int(bool(done) or reached) and u16(vm.peek(PREP, 2)) == key, "one-shot marker")
    return [mode, motion, hex(kind), allowed, flags, before, new, old, count, spent]


def run(vm, j, x, extra="ordinary"):
    proof, hit = owner(vm, j, familiarity=30000 if x == 2 else None)
    k = CASTS[x][0]
    i, qty = load(vm, [CASTS[x]])[k]
    check(gate(vm, k) == 1, "actor can use selected item")
    code = activate(vm, k, roll=0 if extra == "roll" else 61777)
    skipped = 0x1F54F60 in vm.history
    check(code == int(not skipped) and skipped == (extra == "roll"), "low byte disposition")
    check(vm.val(PREP + 4) == qty - 1 + skipped, "consumption branch")
    print("key", hex(k), extra, code, skipped, vm.val(vm.roll_state), flush=True)
    ready(vm)
    p = notice(vm)[0][1]
    verify = review(vm, j, k, True, qty)
    if extra == "capacity":
        vm.put(PREP + 4, p32(qty))
    if extra == "low":
        vm.put(PREP + 4, p32(qty - 2))
    remaining = vm.val(PREP + 4)
    history = []
    flags = ["ineligible", "zero", "blocked", "type"] if extra == "operands" else []
    for n in range(40):
        mode = flags[n] if n < len(flags) else "normal"

        def after(vm, res):
            history.append(settle(vm, p, k, mode=mode))

        d = damage(vm, hit, after)
        history[-1].append(d)
        if n == 0:
            check(
                history[-1][1:4] == [26, "0x1909", int(mode != "ineligible")],
                "actual attack motion",
            )
        if len(history) >= 3 and history[-3][9]:
            break
    done = next(i + 1 for i, r in enumerate(history) if r[9])
    check(
        history[-1][8] == min(remaining + 1, qty) and len(history) == done + 2,
        "single bounded return",
    )
    if extra != "operands":
        check(done == (7, 8, 7, 7, 9, 8)[x], "contacts to refund")
    tick(vm, 1.0)
    check(len(notice(vm)) == 1 and vm.peek(p + 0xB8, 1) == b"\1", "one tick later")
    return [j, x, extra, code, skipped, verify, qty, remaining, done, history, vm.fp(p + 0x20)]


def main():
    vm = install(init_cast())
    rows = [run(vm, j, x) for j, x in ((0, 0), (0, 1), (0, 2), (0, 3), (1, 4), (1, 5))]
    rows.extend(run(vm, 0, 0, tag) for tag in ("capacity", "low", "roll", "operands"))
    write(
        "spell-return.json",
        dict(
            scope="Generated set owners and current spell donors. Repeated unguarded katana contacts with zero elapsed time until two contacts beyond refund, then a one-unit status step. Operands are packet controls, capacity and low alter remaining charges.",
            columns="set_index cast_index experiment consumption_code preserved trigger capacity initial contacts_to_threshold history later_lifetime".split(),
            history_columns="mode motion kind eligible guard_flags progress_before progress_after charges_before charges_after terminal channels".split(),
            config={hex(k): vm.cfg[k] for k in (0x2A5A, 0x69B7, 0x9370, 0xB261, 0x3DF8)},
            rows=rows,
        ),
    )
    write("spell-return-native.json", vm.receipt())
    print("PASS", len(rows), sum(len(r[9]) for r in rows))


if __name__ == "__main__":
    main()
