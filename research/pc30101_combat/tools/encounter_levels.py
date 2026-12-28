"""Check every plottable placement and mission level through the original readers."""

from collections import Counter

import unicorn as u
from enemy_builder import RULES, WORLD
from enemy_builder import configure as enemy
from geography import Atlas
from lab import check, p16, p32, u16, u32, write
from machine import MANAGER, PLAYER, SCRATCH, Lab, q
from motion_index import compact
from motion_source import i16
from status_factory import permit, pointer

ROOT = 0x40000000
AREAS = 0x40200000
MAPS = 0x40400000
ZONES = 0x40600000
CAP = 0x40800000
CACHE = 0x40A00000
PLACE = SCRATCH + 0x100
OBJECT = SCRATCH + 0x600
ROW = SCRATCH + 0x900
SESSION = WORLD + 0x100
HEAD = WORLD + 0x3000


def make_index(vm, atlas):
    vm.buffer(ZONES, 0x40000)
    vm.put(MANAGER + 0x278, q(ZONES))
    vm.put(ZONES, q(ZONES + 0x1000))
    vm.put(ZONES + 0x1000, vm.ar[720])
    vm.put(ZONES + 0x28, q(ZONES + 0x4000))
    sentinel = ZONES + 0x4100
    vm.put(ZONES + 0x4000, q(sentinel))
    vm.put(sentinel + 0x19, b"\x01")
    keys = sorted(atlas.regions)

    def insert(a, b, parent):
        if a == b:
            return sentinel
        i = (a + b) // 2
        key = keys[i]
        addr = ZONES + 0x5000 + i * 64
        target = ZONES + 0x1008 + atlas.regions[key][0] * 216
        vm.put(addr, q(insert(a, i, addr)) + q(parent) + q(insert(i + 1, b, addr)))
        vm.put(addr + 0x20, p32(key[0] * 65536 + key[1]))
        vm.put(addr + 0x28, q(target))
        return addr

    vm.put(sentinel + 8, q(insert(0, len(keys), sentinel)))
    for world, code in keys:
        vm.run(0x5898C4, rcx=ZONES, rdx=world, r8=code)
        check(
            vm.reg_get("rax") == ZONES + 0x1008 + atlas.regions[(world, code)][0] * 216,
            ("region tree", world, code),
        )


def configure(vm, atlas):
    enemy(vm)
    for a in (
        0x6F6FC0,
        0x6F7004,
        0x6F7118,
        0x95933C,
        0x1BDD796,
        0x5EEC88,
        0x1BB4802,
        0x5FD48,
        0xE9D51C,
        0x1E31754,
        0x5878B8,
        0x58790C,
        0x587990,
        0x597E38,
        0x597E70,
        0x597F5C,
        0x587634,
        0x5873A0,
        0x1BA8900,
        0x5880CC,
        0x588170,
        0x588518,
        0x588F14,
        0x588F68,
        0x589798,
        0x1BA8952,
        0xE9D57C,
        0x58858C,
        0x588FF0,
        0x588E0C,
        0x588ED0,
        0x1AF0F9A,
        0x5898C4,
        0x588210,
        0x588294,
        0x587FC4,
        0x588048,
        0x23FFFD0,
        0xF0E888,
        0xE9CB38,
        0x1DCCAD8,
    ):
        permit(vm, a)
    vm.resource(ROOT, 0, vm.ar[478], 408, 344, 2, 521, True)
    vm.resource(AREAS, 0x600, vm.ar[301], 132, 84, 2, 197, True)
    vm.resource(MAPS, 0x260, vm.ar[408], 208, 202, 1, 193, True)
    vm.resource(CAP, 0xB00, vm.ar[457], 48, 41, 1, 317, True)
    vm.buffer(CACHE, 0x200000)
    vm.constant(0x48F1660, q(CACHE), "grid cache")
    make_index(vm, atlas)
    handles = {}
    for idx, g in enumerate(atlas.maps.values()):
        where = CACHE + 0x1000 + idx * 0x40000
        handles[g.key] = where
        vm.put(where + 0x2C8, p32(1))
        block = where + 0x400
        vm.put(where + 0x1A8, q(block))
        vm.put(where + 0x1000, g.data)
        index = where + 0x1006
        tiles = index + 4 * g.height
        vm.put(
            block + 0x468,
            q(tiles)
            + q(index)
            + p32(g.width)
            + p32(g.height)
            + q(len(g.data) - 6 - 4 * g.height)
            + b"\x01",
        )
    vm.handle_counts = Counter()

    def lookup(uc, ip, size, ctx):
        sp = vm.reg_get("rsp")
        end = pointer(vm, sp)
        key = vm.reg_get("edx")
        if ip == 0x95933C:
            check(
                end == 0x6F7133 and key == vm.val(PLACE) and vm.reg_get("rcx") == WORLD,
                "placement context",
            )
            value = OBJECT
        else:
            check(
                ip == 0x588F68
                and end == 0x588F45
                and key in handles
                and vm.reg_get("rcx") == CACHE,
                ("cache", ip, key),
            )
            value = handles[key]
        vm.handle_counts[hex(ip)] += 1
        vm.reg_set("rax", value)
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", end)

    for ip in (0x95933C, 0x588F68):
        vm.uc.hook_add(u.UC_HOOK_CODE, lookup, begin=ip, end=ip)


def caps(vm):
    raw = vm.ar.rows(457, 48, 100)
    by_progress = {r[41]: i16(r, 34) for r in raw}
    check(sorted(by_progress) == list(range(1, 101)), "progress rows")
    out = []
    for k in range(256):
        vm.put(RULES + 0x1058, bytes([k]))
        x = vm.run(0x23FFFD0) & 65535
        check(x == max(0, by_progress.get(k, 0) - 1000), ("cap", k, x))
        out.append(x)
    return out


def run(vm, mission, r, stage, extra):
    vm.put(PLACE, r)
    vm.put(OBJECT + 0x120, p32(u16(mission, 344)))
    vm.put(RULES + 0x1010, bytes([stage, mission[348]]))
    vm.put(PLAYER + 0x7938, p16(extra))
    return vm.run(0x6F6FC0, rcx=PLACE) & 65535


def main():
    vm = Lab()
    atlas = Atlas(vm.ar)
    configure(vm, atlas)
    values = caps(vm)
    print("caps", values[18:24], values[99:102], flush=True)
    totals = Counter()
    details = []
    base = Counter()
    ids = set()
    offsets = Counter()
    starts = []
    jumps = []
    same = 0
    probes = []
    for i, j, r, _ in atlas.places:
        s, idx, ls, add, meta = atlas.resolve(i, j, r)
        m = atlas.missions[atlas.files[i][0]]
        totals[s.value] += 1
        if ls:
            trial = [run(vm, m, r, t, 0) for t in range(1, 5)]
            lift = [run(vm, m, r, 4, d) for d in (25, 1600)]
            check(
                trial == ls and lift == [ls[3] + d * add for d in (25, 1600)],
                ("level", i, j, trial, ls, lift, add, meta),
            )
            ids.add(u32(r, 4))
            base[ls[3]] += 1
            offsets[(ls[1] - ls[0], ls[2] - ls[0])] += 1
            same += int(ls[0] == u16(m, 374))
            starts.append(ls[0])
            if meta and meta[3] != meta[4]:
                jumps.append([i, j, meta])
            if (i, j) in ((1440, 105), (820, 16), (1186, 38), (1186, 219), (498, 0), (388, 0)):
                probes.append([i, j, ls, add, lift])
        details.append([i, j, u32(r), s.value, idx, ls, add, meta])
        if len(details) % 2000 == 0:
            print("tested", len(details), flush=True)
    n = sum(base.values())
    bounds = dict(
        min1=min(starts),
        max1=max(starts),
        min4=min(base),
        max4=max(base),
        exact1000=base[1000],
        over1000=sum(v for k, v in base.items() if k > 1000),
        standard_steps=offsets[(150, 370)],
        first_not_mission=n - same,
        affected=sum(bool(z[6]) for z in details),
        templates=len(ids),
        tested=n,
        checks=vm.totals["0x6f6fc0"],
    )
    print(totals, bounds, jumps, probes, flush=True)
    check(
        n == 8658 and len(ids) == 682 and len(jumps) == 3 and bounds["checks"] == n * 6,
        "placement coverage",
    )
    check(
        [
            bounds[k]
            for k in ("first_not_mission", "affected", "exact1000", "over1000", "standard_steps")
        ]
        == [4909, 7849, 7493, 659, 8332],
        "static distribution",
    )
    binding = compact("placement-levels", details)
    write("encounter-levels-native.json", vm.receipt())
    write(
        "encounter-levels.json",
        dict(
            scope="Unforced static placement context. The external scene handle supplies the mission, and the cache supplies archive grids. No runtime fallback is imputed.",
            counts=dict(totals),
            bounds=bounds,
            binding=binding,
            calls=dict(vm.handle_counts),
            grids=atlas.grid_info,
            grid_fields="world map408 key717 name08 archive00 width height segments sha256".split(),
            zones=atlas.region_labels,
            zone_fields="row zh en world stages".split(),
            regions=[[w, c, *v] for (w, c), v in atlas.regions.items()],
            region_fields="world code row slot adjustment".split(),
            corrected=jumps,
            examples=probes,
            cap_by_byte=values,
            placement_fields="ordinal row id source index levels add_delta region_or_reason".split(),
            region_fields_detail="world x y center selected slot adjustment".split(),
        ),
    )


if __name__ == "__main__":
    main()
