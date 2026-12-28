"""Distinguish constant reset stores from preserved and pre-existing bytes."""

from itertools import groupby

from lab import check, digest, p32, write
from machine import ACTOR, BANK, STATE, Lab, f, q

MEM = ACTOR + 0x2DC0
SECTIONS = (("state", STATE, 0x7C0), ("D", BANK, 0xC00), ("status", MEM, 0x360))
CANARIES = (0x53, 0xA7, 0, 255)


def reset_ranges(vm):
    vm.allow(0x31569C)
    vm.allow(0x99D68C, 0x99E446, "current D reset")
    vm.allow(0x253E74, 0x2540ED, "current effect state reset")


def reset(vm, stat=STATE, bank=BANK, mem=MEM):
    vm.put(stat + 0x7C0, q(bank))
    vm.run(0x31569C, rcx=stat)
    check((0x99D68C in vm.history) == bool(bank), "D tail guard")
    vm.run(0x253E74, rcx=mem)


def collect(vm, with_bank):
    results = {name: [] for name, _, _ in SECTIONS}
    for k in CANARIES:
        for _, base, n in SECTIONS:
            vm.put(base, bytes([k]) * n)
        reset(vm, bank=BANK if with_bank else 0)
        for name, base, n in SECTIONS:
            results[name].append(vm.peek(base, n))
    return results


def summarize(versions):
    data = []
    for vs in zip(*versions, strict=True):
        if vs == CANARIES:
            data.append(None)
        else:
            check(len(set(vs)) == 1, ("unexpected reset", len(data), vs))
            data.append(vs[0])
    offset = 0
    runs = []
    for kind, g in groupby(data):
        start = offset
        offset += len(list(g))
        if kind is not None:
            runs.append([hex(start), hex(offset), kind])
    return dict(
        window=offset,
        constants=len(data) - data.count(None),
        preserved=data.count(None),
        runs=runs,
        constant_mask_sha256=digest(bytes(x is not None for x in data)),
    )


def main():
    vm = Lab()
    reset_ranges(vm)
    full = collect(vm, True)
    empty = collect(vm, False)
    stats = {name: summarize(v) for name, v in full.items()}
    check(
        [full[k] == empty[k] for k in ("state", "D", "status")] == [True, False, True],
        "bank pointer coverage",
    )
    check(summarize(empty["D"])["constants"] == 0, "null D")
    for key, off, blob in [
        ("state", 0x1A8, f(1) * 2),
        ("state", 0x1CC, p32(100) * 10),
        ("D", 0x2FC, p32(0xFFFFFFFF)),
        ("D", 0xAFC, p32(0xFFFFFFFF)),
        ("status", 0x80, f(1)),
        ("status", 0x3C, f(1) * 2),
    ]:
        check(
            all(v[off : off + len(blob)] == blob for v in full[key]),
            ("reset witness", key, hex(off)),
        )
    print({k: (v["window"], v["constants"], v["runs"][-1]) for k, v in stats.items()})
    write(
        "reset.json",
        dict(
            scope="Four fill values, with and without the stat pointer to D. Ranges exclude externally initialized storage. Unwritten bytes remain unknown.",
            patterns=CANARIES,
            run_columns=["start", "exclusive_end", "byte"],
            sections=stats,
        ),
    )
    write("reset-native.json", vm.receipt())


if __name__ == "__main__":
    main()
