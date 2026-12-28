"""Supply a local player lookup and a reversible two-record level store for the temporary actor."""

from contextlib import contextmanager

import unicorn as u
from lab import check, p32, u32
from machine import ACTOR, HANDLE, PLAYER, STATE, STORE, q
from status_factory import permit, pointer

REGISTRY = 0x4BA00000
LOCAL = REGISTRY + 0x2000
HEAD = REGISTRY + 0x12000


def prepare(vm):
    if getattr(vm, "level_query", False):
        return
    vm.buffer(REGISTRY, 0x14000)
    vm.put(REGISTRY + 0x1360, q(LOCAL))
    vm.put(LOCAL + 0x3A0, q(ACTOR))
    check(vm.val(LOCAL + 0xAB94) == 0, "local index")
    for a in (0x6FD668, 0x6FD6F8, 0x5844EC, 0x58576C):
        permit(vm, a)

    def read_final(uc, ip, size, data):
        t = vm.reg_get("rbp") - 0x30
        vm.spirit_parts.append(
            [vm.val(t + i) for i in (8, 0x34, 0x25CC, 0x25D4, 0x2758, 0x2770)] + [vm.reg_get("eax")]
        )

    vm.uc.hook_add(u.UC_HOOK_CODE, read_final, begin=0x314669, end=0x314669)
    vm.level_query = True


@contextmanager
def roster_view(vm, roster, ranks=None):
    from spirit_actor import HEAP

    prepare(vm)
    pool = vm.spirit_heap
    check(not pool.active, "temporary guardian objects escaped")
    pool.cursor = HEAP
    vm.spirit_parts = []
    old = vm.peek(PLAYER + 0x108, 0x38)
    previous = vm.peek(0x4EADBC8, 8)
    vm.constant(0x4EADBC8, q(REGISTRY), "local player registry during guardian reconstruction")
    check(
        pointer(vm, HANDLE) == PLAYER and pointer(vm, ACTOR + 0x2D90) == STATE, "local stat owner"
    )
    first = HEAD + 0x100
    keys = roster if ranks is None else ranks
    for i, (k, level) in enumerate(keys):
        where = first + i * 64
        vm.put(where + 8, q(where - 64 if i else HEAD))
        vm.put(where + 0x10, p32(k))
        vm.put(where + 0x20, p32(level))
    vm.put(PLAYER + 0x110, q(HEAD))
    vm.put(PLAYER + 0x120, q(HEAD + 64))
    vm.put(PLAYER + 0x138, q(0))
    vm.put(HEAD + 64, q(first) + q(first + 64 * (len(keys) - 1) if keys else HEAD))
    try:
        check(
            [vm.run(0x5844EC, rcx=HANDLE, rdx=k) for k in [x[0] for x in roster] + [0xFFFFFFFF]]
            == [dict(keys).get(x[0], 0) for x in roster] + [0],
            "player guardian level records",
        )
        yield
        check(
            not pool.active,
            ("retained allocations", len(pool.active), [hex(i) for i in list(pool.active)[:4]]),
        )
        check(
            0x5844EC in vm.history
            and 0x6FD994 in vm.history
            and 0x6FD668 in vm.history
            and len(vm.spirit_parts) == 1,
            (
                "missing guardian stage",
                [hex(a) for a in (0x5844EC, 0x6FD994, 0x6FD668) if a not in vm.history],
                vm.spirit_parts,
            ),
        )
        proto, level, main, extra, subtotal, defense, result = vm.spirit_parts[0]
        first = next(k for k, b in vm.guard.items() if u32(b, 0x38) == proto)
        check(
            level == dict(keys).get(first, 0)
            and main == vm.val(STORE + 0x589C) + subtotal
            and result == main + extra == vm.val(STATE + 0x1B0),
            (
                "guardian terms",
                vm.spirit_parts,
                first,
                dict(keys),
                vm.val(STORE + 0x589C),
                vm.val(STATE + 0x1B0),
            ),
        )
    finally:
        vm.put(PLAYER + 0x108, old)
        vm.constant(0x4EADBC8, previous, "restored session registry")
