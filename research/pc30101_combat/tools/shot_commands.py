"""Read installed projectile commands with a stop at the next script basic block."""

import unicorn as u
from lab import check, p16, p32, write
from machine import STACK, Lab, q
from shot_program import CELLS, HDR, OBJ, SCOPE, TOP, VM, bind, install
from status_factory import permit

INSTANCE = VM + 0x45000
CALLS = {
    "Shot::GetRequestCommand": 0x3C9EAA0,
    "Shot::ClearRequestCommand": 0x3C9EAB0,
    "Status::Get": 0x3C9AF20,
    "Status::Set": 0x3C9AF10,
}


def setup(vm):
    bind(vm, CALLS)
    vm.constant(0x48F1A38, q(INSTANCE), "active script instance")
    for a in (
        0x5FED0,
        0x6001C,
        0x8C05A4,
        0x981F6C,
        0x9A1954,
        0x4984B8,
        0x870760,
        0x62044,
        0x5DDC4C,
        0x5DDD04,
        0x5DDE18,
        0x60D18,
        0x60B50,
        0x49760C,
        0x5DD458,
    ):
        permit(vm, a)
    vm.allow(0xC41860, 0xC4199D, "16 byte local frame copy")
    vm.stops = set()

    def boundary(uc, pc, n, data):
        if vm.val(HDR + 0x80) in vm.stops:
            uc.emu_stop()

    vm.uc.hook_add(u.UC_HOOK_CODE, boundary, begin=0x60E51, end=0x60E51)


def step(vm, program, pc, stops, command, status=0, arg=False):
    x = vm.programs[program]
    check({pc, *stops} <= x.ops.keys(), "boundary alignment")
    install(vm, x, pc, 0xBF1E7 if program == 230 else 0x557B2)
    vm.put(OBJ + 0x390, p32(command & 0xFFFFFFFF))
    vm.put(INSTANCE + 0x18, p32(status) + p32(100))
    if arg:
        vm.put(VM + 0xC8, q(SCOPE + 0x100))
        vm.put(SCOPE + 0x108, q(SCOPE + 0x200))
        vm.put(SCOPE + 0x220, q(VM + 0x20000))
        vm.put(SCOPE + 0x22C, p16(128))
        vm.put(TOP + 0x18, q(1))
        vm.put(TOP + 0x90, q(1))
        vm.put(CELLS, p32(status) + p16(1) + p16(0))
    vm.stops = stops
    vm.uc.context_restore(vm.start_state)
    vm.history = []
    vm.error = None
    vm.put(STACK - 0x1000, bytes(0x1800))
    vm.reg_set("rsp", STACK - 8)
    vm.reg_set("rcx", VM)
    try:
        vm.uc.emu_start(0x60DD0, 0x70000000, count=20000)
    except u.UcError as exc:
        vm.error = vm.error or str(exc)
    pos = vm.val(HDR + 0x80)
    check(
        not vm.error
        and vm.reg_get("rip") == 0x60E51
        and pos in stops
        and vm.reg_get("rsp") == STACK - 0x60,
        (
            "stop",
            program,
            pc,
            command,
            status,
            vm.error,
            hex(vm.reg_get("rip")),
            pos,
            vm.trace[-4:],
            list(map(hex, vm.history[-8:])),
        ),
    )
    vm.totals["0x60dd0"] += 1
    return [
        program,
        pc,
        status,
        command,
        pos,
        vm.val(INSTANCE + 0x18),
        vm.val(INSTANCE + 0x1C),
        vm.val(OBJ + 0x390),
        [v[1] - 4 for v in vm.trace],
    ]


def main():
    vm = Lab()
    setup(vm)
    rows = []
    for key in (-1, 0, 1, 2, 7):
        for j, pc, h, stops, changed in (
            (230, 11204, 0, {11252}, 1 if key == 0 else 2),
            (230, 11874, 1, {11908, 11910}, 2 if key == 1 else None),
            (315, 13058, 1, {13092, 13138, 13140}, {1: 2, 2: 3}.get(key)),
        ):
            row = step(vm, j, pc, stops, key, h)
            check(
                row[5:8]
                == ([h, 100, key & 0xFFFFFFFF] if changed is None else [changed, 0, 0xFFFFFFFF]),
                ("status", row),
            )
            rows.append(row)
    print(rows[:4], flush=True)
    for status in range(4):
        row = step(vm, 230, 11160, {11204, 11274, 14090, 19528}, 1, status, True)
        check(row[4] == [11204, 11274, 14090, 19528][status], ("main routing", row))
        rows.append(row)
    for command in (-1, 0, 1, 2, 7):
        row = step(vm, 230, 11160, {11252}, command, 0, True)
        check(row[5:8] == [1 if command == 0 else 2, 0, 0xFFFFFFFF], "main to status")
        rows.append(row)
    check(len(rows) == 24, "command matrix")
    write(
        "shot-commands.json",
        dict(
            scope="Native conditional routing through original game callbacks. Script instance cells and one integer argument supplied at entry. Stops at the next checked opcode, before audiovisual requests.",
            columns="member start prior command stop stored clock command_after call_offsets".split(),
            rows=rows,
        ),
    )
    write("shot-commands-native.json", vm.receipt())


if __name__ == "__main__":
    main()
