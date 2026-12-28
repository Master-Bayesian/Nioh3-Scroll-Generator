"""Read the current status resource tables and the dispatcher/constructor call graph."""

from collections import Counter

from clans import MEM, STATUS, status_setup
from explore import texts
from lab import (
    Archive,
    check,
    u16,
    u32,
    write,
)
from machine import ACTOR, STATE, Lab, q
from resources import extras

SOURCES = 0x34000000
ALLOC = 0x255384
WRAPPER = 0x2518C4
COLD = 0x1B3E3CA
CONSTRUCTORS = (0x25067C, 0x2504A4, 0x25058C, 0x2503E0, 0x2500AC)
ALLOC_AUX = (0x2538C0, 0x253840, 0x2537C0)
CORE = (
    0x253560,
    0x253638,
    0x253878,
    0x2537F8,
    0x253778,
    0x253898,
    0x253818,
    0x253798,
    0x6FA98C,
    0x6FA918,
    0x6FA8A4,
    0x6FA9B8,
    0x6FA944,
    0x6FA8D0,
)


def calls(im, entry, also_jumps=False):
    out = set()
    for x in im.dis(entry):
        if (x.mnemonic == "call" or (also_jumps and x.mnemonic == "jmp")) and x.op_str.startswith(
            "0x"
        ):
            out.add(int(x.op_str, 0))
    return out


def graph(im):
    candidates = calls(im, WRAPPER) | calls(im, COLD)
    constructors = set(CONSTRUCTORS)
    allocators = set()
    special = []
    for a in sorted(candidates):
        if a not in im.fn:
            special.append([hex(a), "leaf"])
            continue
        inside = calls(im, a, True)
        if ALLOC not in inside:
            special.append([hex(a), [hex(x) for x in sorted(inside)]])
            continue
        allocators.add(a)
        for c in inside - {ALLOC}:
            if c in im.fn and im.fn[c] - c < 1024:
                constructors.add(c)
            else:
                special.append([hex(a), "callee", hex(c)])
    third = Counter(hex(b) for c in constructors for b in calls(im, c, True) if b not in CORE)
    return allocators, constructors, third, special


def configure(vm):
    extras(vm)
    vm.desc = status_setup(vm)
    vm.sources = {u16(r, 40): r for r in vm.ar.rows(90, 44, 477)}
    check(len(vm.sources) == 477 and len(vm.desc) == 289, "source and descriptor identities")
    vm.resource(SOURCES, 0x7A8, vm.ar[90], 44, 40, 2, 1291, include_zero=True)
    vm.allow(0x25170C)
    vm.allow(0x25175C)
    vm.allow(0x2517F0, 0x25180F)
    vm.allow(0x189E70, 0x189E84)
    vm.put(MEM + 0x360, q(ACTOR))
    vm.put(ACTOR + 0x2D90, q(STATE))
    for k, b in vm.sources.items():
        ptr = vm.run(0x25170C, rcx=SOURCES, rdx=k)
        check(vm.peek(ptr, 44) == b, ("source", hex(k)))
    for k, b in vm.desc.items():
        if k:
            ptr = vm.run(0x356180, rcx=STATUS, rdx=k)
            check(vm.peek(ptr, 28) == b, ("descriptor", hex(k)))
    print("bound", len(vm.sources), len(vm.desc), flush=True)


def main():
    vm = Lab()
    configure(vm)
    x, y, extra, special = graph(vm.image)
    print("factory", len(x), len(y), "secondary", extra.most_common(20), "abnormal", special[:12])
    targets = Counter(u16(r, 42) for r in vm.sources.values())
    print(
        "targets",
        len(targets),
        "unbound",
        list(map(hex, targets.keys() - vm.desc.keys())),
        [(hex(k), targets[k]) for k in (0x312, 0x9F, 0x17D, 0x354, 0x31, 0x6F)],
    )
    print(
        "sources",
        Counter(u32(b, 24) for b in vm.sources.values()),
        "flag8",
        Counter(bool(u32(b, 8) & 8) for b in vm.desc.values()),
    )
    labels = {u32(r, 0) for r in vm.desc.values()} - {0, 0xFFFFFFFF}
    langs = []
    for i, b in enumerate(Archive(17).members):
        look = {k: t for k, t in texts(b) if k in labels}
        if len(look) > 8:
            langs.append(
                [i, len(look), look.get(u32(vm.desc[0x312])), next(iter(look.values()))[:55]]
            )
    print("language", sorted(langs, key=lambda x: -x[1])[:17])
    write(
        "status-walk.json",
        dict(
            allocating_wrappers=list(map(hex, sorted(x))),
            constructor_candidates=list(map(hex, sorted(y))),
            further_calls=extra,
            other=special,
            localization_candidates=langs,
        ),
    )


if __name__ == "__main__":
    main()
