"""Bind an installed Familiar item and its source, then exercise the four-slot control flow."""

from itertools import product

from familiar_program import FAMILIAR
from lab import check, p32, u16, u32, write
from machine import ACTOR, STACK, STATE, Lab, f, q
from names import labels
from status_domain import MEM
from status_factory import make, mirror, permit, pointer
from status_insert import reset
from status_source import apply_source, sources

T = 0x3DCC440
ITEMS = [
    (60, 1920, 226, 0, 663),
    (48, 1984, 227, 1, 1285),
    (3, 1985, 228, 2, 1286),
    (58, 1986, 229, 22, 1474),
]
META = 0x42500000
LINK = META + 0x1000
CTRL = META + 0x2000
SHOTS = META + 0x10000


def setup(vm):
    sources(vm)
    vm.buffer(META, 0x20000)
    vm.put(MEM + 0x1C, f(1.0))
    vm.put(STATE + 0x1AC, f(1.0))
    vm.put(ACTOR + 0x3A0, q(ACTOR))
    vm.put(ACTOR + 0x3B0, q(0))
    vm.put(LINK, q(ACTOR) + q(CTRL))
    vm.put(CTRL + 0xE0, q(ACTOR))
    vm.put(CTRL, q(META))
    vm.constant(0x4EC2658, q(META + 0x7000), "empty projectile registry")
    vm.put(META + 0x7008, q(META + 0x7200))
    probe = make(vm, 0x369)
    check(probe["table"] == T, "Familiar factory")
    for off in (
        0,
        0x10,
        0x18,
        0x20,
        0x28,
        0x30,
        0x50,
        0x78,
        0xB0,
        0xC8,
        0xE0,
        0xE8,
        0xF0,
        0xF8,
        0x100,
        0x108,
    ):
        mirror(vm, T, off, off not in (0x18, 0xC8))
    for fn in (
        0x355B70,
        0x355FE4,
        0x355FD0,
        0x3DB5F4,
        0x3C68AC,
        0x13B56C0,
        0x2310ED4,
        0x2310EEC,
        0x9579D0,
        0x24F510,
        0xAF8900,
        0x6172AC,
        0x251DAC,
        0x3549B8,
        0x25035C,
        0x6F9E54,
        0x252A28,
        0x252B64,
        0x252C04,
        0x252C84,
    ):
        permit(vm, fn)


def bind(vm):
    src = vm.ar.rows(90, 44)
    items = vm.ar.rows(282, 416)
    cores = vm.ar.rows(216, 84)
    proto = vm.ar.rows(758, 272)
    out = []
    text = labels()
    check(
        len({src[s][:40] + src[s][42:] for c, i, s, v, p in ITEMS}) == 1, "identical except source"
    )
    for c, i, s, v, p in ITEMS:
        key = u16(cores[c], 28)
        item = items[i]
        effect = u16(item, 0x17E)
        target = u16(src[s], 42)
        check(
            key == u16(item, 0x152)
            and effect == u16(src[s], 40)
            and target == 0x369
            and p in FAMILIAR,
            "source mapping",
        )
        reset(vm)
        [(kind, obj)] = apply_source(vm, effect)
        check(
            kind == target
            and pointer(vm, obj) == T
            and vm.val(obj + 0x110) == v
            and not pointer(vm, obj + 0x108),
            ("runtime selector", i, v, kind),
        )
        print(
            "source",
            i,
            hex(effect),
            vm.val(obj + 0x110),
            vm.val(obj + 0x14),
            vm.fp(obj + 0x20),
            flush=True,
        )
        vm.run(
            0x355B70,
            0x23161FA,
            rcx=obj,
            rdx=MEM,
            xmm2=1.0,
            r9=0,
            stack=STACK - 8,
            stop_sp_delta=-0xB8,
        )
        what = vm.reg_get("ebx")
        check(
            0x2316178 in vm.history and vm.reg_get("ecx") == what and vm.reg_get("edx") == 0,
            "allocation type and vacant ID",
        )
        check(
            what == u32(proto[p], 20) and vm.reg_get("edi") == 4 and u32(proto[p], 108) == 0x395E,
            "allocation",
        )
        out.append(
            [
                c,
                i,
                hex(key),
                text["zh"].get(u32(item, 104)),
                text["en"].get(u32(item, 104)),
                s,
                hex(effect),
                hex(target),
                v,
                p,
                hex(what),
                vm.fp(obj + 0x20),
            ]
        )
    return obj, out


def control(vm, obj):
    vm.put(ACTOR + 0x3B0, q(LINK))
    vacancies = []
    vm.uc.ctl_flush_tb()
    for prior in range(5):
        vm.put(obj + 0x10C, p32(prior))
        vm.run(0x23161A6, 0x231625D if prior == 4 else 0x23161EF, rsi=obj)
        check(vm.reg_get("edi") == 4 - prior, "pending requests")
        vacancies.append(4 - prior)
    out = []
    for mask, start, available in product(range(16), range(5), [0, 1]):
        vm.put(obj + 0x108, p32(start) + p32(start))
        vm.put(LINK + 8, q(CTRL if available else 0))
        current = [-1] * 4
        for j in range(4):
            slot = SHOTS + j * 0x1000
            vm.put(obj + 0xA8 + 24 * j, q(slot if mask & (1 << j) else 0))
            vm.put(slot + 0x390, p32(0xFFFFFFFF))
        target = next((i for i in range(start, 4) if mask & (1 << i)), None)
        if target is not None and available:
            vm.run(0x2321650, 0x957A01, rcx=obj, stack=STACK - 8, stop_sp_delta=-0x88)
            current[target] = 1
            taken = None
        else:
            taken = vm.run(0x2321650, rcx=obj) & 255
            check(taken == int(target is not None), "acquire result")

        def commands():
            return [vm.val(SHOTS + 0x1000 * j + 0x390) for j in range(4)]

        final = vm.val(obj + 0x108)
        count = vm.val(obj + 0x10C)
        check(
            final == (target + 1 if target is not None else 4) and count == start + int(taken == 1),
            "cursor or consumption",
        )
        check(commands() == [c & 0xFFFFFFFF for c in current], "shot command")
        vm.run(0x2319E80, rcx=obj)
        check(commands() == [2 if mask & (1 << i) else 0xFFFFFFFF for i in range(4)], "end command")
        out.append([mask, start, available, target, final, count, taken, current])
    return vacancies, out


def main():
    vm = Lab()
    setup(vm)
    obj, rows = bind(vm)
    pending, trials = control(vm, obj)
    print("status", len(trials), rows[-1], flush=True)
    write(
        "familiar-status.json",
        dict(
            scope="Source insertion, activation through first allocation request, independently supplied slot occupancy. With a controller stop at command write before aiming and count increment. No allocator success or physical trigger simulated.",
            source_columns="core item key zh en source_row source status selector prototype type duration".split(),
            sources=rows,
            attempts_by_prior=pending,
            slot_columns="mask start controller target cursor count complete_return commands".split(),
            slots=trials,
        ),
    )
    write("familiar-status-native.json", vm.receipt())


if __name__ == "__main__":
    main()
