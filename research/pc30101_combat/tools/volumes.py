"""Materialize skill-linked ordinary reward items into disposable records only."""

from collections import Counter

from lab import check, digest, p32, u16, u32, write
from machine import ACTOR, NODE, SCRATCH, STATE, Lab, q
from reward_slots import BANKS, bench
from skill_books import bindings, inventory
from status_factory import permit, pointer


def setup(vm):
    bench(vm)
    vm.allow(0x548E60, 0x548F88, "record assignment through final return")
    for a in (
        0x5972C0,
        0x3033E4,
        0x3034C4,
        0xD0DE38,
        0xD0DE58,
        0xB0804C,
        0x3469EC,
        0x348148,
        0x347ECC,
        0x4B4BB4,
        0xC3E8F0,
    ):
        permit(vm, a)
    vm.resource(0x3E800000, 0x68, vm.ar[282], 416, 0x152, 2, 8191)
    vm.constant(0x4EB9D50, q(NODE + 0x1000), "controlled progress record")
    vm.constant(0x4EB9DB0, q(NODE + 0x4000), "local record number")
    vm.put(NODE + 0x1008, q(NODE + 0x2000))
    vm.put(NODE + 0x2010, b"\x01")
    vm.put(NODE + 0x4000, q(NODE + 0x5000))
    vm.put(NODE + 0x5008, q(9000))


def substitutions(vm, items, books, groups, grants, active):
    from struct import iter_unpack

    from lab import EXE, GAME, pefile, read

    raw = read(GAME / "Nioh3.exe", EXE)
    pe = pefile.PE(data=raw, fast_load=True)
    section = pe.get_section_by_rva(0x47EF140)
    data = pe.get_data(0x47EF140, 96)
    pin = "852bfe1506c3258e8becd03e7ce5caf1b847a0f326bd8b8a0413500d697c9ea6"
    check(
        section.Name.startswith(b".data") and digest(data) == pin, "four static replacement lists"
    )
    vm.allow(0x1AFF810, 0x1AFF842, "four current item replacement selectors")
    permit(vm, 0x11BB0A0)
    for p in range(0, 96, 2):
        vm.constant(0x47EF140 + p, data[p : p + 2], "pinned initialized replacement table")
    pairs = [list(iter_unpack("<HH", data[i : i + 24])) for i in range(0, 96, 24)]
    from names import labels

    local = labels()

    def name(k):
        return [hex(k)] + [local[a].get(u32(items[k], 0x68)) for a in ("zh", "en")]

    controls = []
    for mode, group in enumerate(pairs, 2):
        check(
            len(dict(group)) == 6 and not set(dict(group)).intersection(books), "book substitutions"
        )
        for old, new in group:
            check(vm.run(0xB0804C, rcx=old, rdx=mode) & 0xFFFF == new, "positive control")
            controls.append([mode, name(old), name(new)])
    output = []
    for mode in (0, 1, 2, 3, 4, 5):
        vm.put(NODE + 0x2010, bytes([mode]))
        vm.put(NODE + 0x5008, q(9000))
        records = materialize(vm, items, books, groups, grants, active)
        if mode == 0:
            output = records
        check(records == output, ("mode", mode))
    return output, controls, pin


def materialize(vm, items, books, groups, grants, active):
    out = []
    for group in sorted(active):
        n = int(group not in groups)
        member, count, off, get, select, send = BANKS[n]
        vm.put(SCRATCH + 8 + n * 4, p32(group))
        for key, num, index, j, a, d, e in grants[group]:
            if key not in books:
                continue
            check(items[key][0x182] not in (1, 2, 3), "gear membership")
            before = pointer(vm, NODE + 0x5008)
            vm.put(STATE, bytes(0xE8))
            ret = vm.run(send, rcx=SCRATCH, rdx=STATE, r8=8 + j, r9=ACTOR)
            result = vm.peek(STATE, 0xE8)
            check(ret == STATE and 0x5972C0 in vm.history and 0x3469EC in vm.history, "flow")
            check(
                [u16(result, k) for k in (0, 2, 4)] == [key, key, num]
                and pointer(vm, STATE + 0x28) == before
                and pointer(vm, NODE + 0x5008) == before + 1,
                ("record", hex(key), result[:54].hex()),
            )
            out.append(
                [
                    member,
                    index,
                    j,
                    group,
                    hex(key),
                    num,
                    items[key][0x182],
                    items[key][0x184],
                    result[0x30],
                    hex(u32(result, 0x18)),
                    digest(result),
                ]
            )
    return out


def main():
    vm = Lab()
    setup(vm)
    cat, items, rules, books, groups, grants = bindings(vm.ar)
    active, _ = inventory(vm.ar, grants, groups, books)
    out, controls, pin = substitutions(vm, items, books, groups, grants, active)
    print("positive control", controls[:2])
    print(
        "materialized",
        len(out),
        len(set(r[4] for r in out)),
        Counter(r[6] for r in out),
        [r for r in out if r[4] == "0x959d"],
    )
    check(len(set(r[4] for r in out)) == 312, "all direct volumes")
    write(
        "volume-records.json",
        dict(
            scope="Original select and materialize path with slot index 8+k, mode bytes 0 through 5 against pinned initialized data, local counter starting at 9000. No inventory, pickup, consumption or save semantics.",
            columns="bank row slot group item quantity template_type template_grade record_grade flags digest".split(),
            modes=list(range(6)),
            rva="0x47ef140",
            table_sha256=pin,
            controls=controls,
            records=out,
        ),
    )
    write("volume-records-native.json", vm.receipt())


if __name__ == "__main__":
    main()
