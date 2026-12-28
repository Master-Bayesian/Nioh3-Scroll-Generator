"""Resolve native scene level, actor flags and Stone branch for placed opponents."""

from encounter_levels import PLACE, SESSION, Atlas
from encounter_levels import configure as stage_tables
from encounter_levels import run as resolve
from enemy_builder import DESC, read_actor
from lab import check, i32, p32, u16, u32
from machine import ACTOR, MANAGER, PLAYER, STATE, indexed, q
from status_factory import permit

SCALE = 0x41000000
STONE = 0x41200000
A = 0x41400000
OPPONENT = ACTOR
S = STATE
CASES = ((1440, 105), (820, 16), (1186, 38), (1186, 219), (498, 0), (34, 9))


def configure(vm):
    vm.atlas = Atlas(vm.ar)
    stage_tables(vm, vm.atlas)
    vm.sites = {(i, n): r for i, n, r, _ in vm.atlas.places}
    vm.by_id = {u32(r, 100): i for i, r in enumerate(vm.templates)}
    for addr in (
        0x6F5790,
        0x6F60A8,
        0x6F6948,
        0x6F6964,
        0x6F66B4,
        0x6F52E0,
        0x6F52F0,
        0x21302C,
        0x586608,
        0x24222BC,
        0x2421C1C,
        0x2422AD0,
        0x2422F54,
        0x6F77F8,
        0xE9E498,
        0x242189C,
        0x24224E8,
    ):
        permit(vm, addr)
    vm.allow(0x1DB8ADC, 0x1DB90F9, "linear interpolation by level")
    vm.allow(0xDD3B40, 0xDD3E25, "level defaults and interpolation")
    vm.allow(0xDD7E80, 0xDD7F04, "lookup by stage and key")
    vm.buffer(A, 0x20000)
    vm.buffer(SCALE, 0x10000)
    vm.defaults = vm.ar.rows(1346, 144, 43)
    check(
        [u16(b, 88) for b in vm.defaults] == sorted({u16(b, 88) for b in vm.defaults}), "key order"
    )
    vm.put(MANAGER + 8, q(SCALE))
    vm.put(SCALE, q(SCALE + 0x1000))
    vm.put(SCALE + 0x1000, vm.ar[1346])
    vm.buffer(STONE, 0x10000)
    vm.stones = vm.ar.rows(1258, 296, 48)
    vm.put(MANAGER + 0xA70, q(STONE))
    vm.put(STONE + 0x1000, vm.ar[1258])
    vm.put(STONE, q(STONE + 0x1000))
    index = indexed(vm.stones, STONE + 0x1008, lambda r: (u16(r, 292), i32(r)))
    vm.put(STONE + 0x18, q(STONE + 0x9000) + q(STONE + 0x9000 + len(index)))
    vm.put(STONE + 0x9000, index)
    vm.put(A + 0x3A0, q(OPPONENT))
    vm.put(A + 0xAB94, p32(0xFFFFFFFF))


def choose(vm, grade):
    vm.put(PLAYER + 0x7398, bytes([int(grade is not None), 4, 0, 0, 0 if grade is None else grade]))


def prepare(vm, loc, stage=4, delta=0, grade=None, role=None):
    i, n = loc
    r = vm.sites[loc]
    (m,) = vm.atlas.files[i]
    mission = vm.atlas.missions[m]
    j = vm.by_id[u32(r, 4)]
    vm.put(SESSION + 0x64, p32(u16(mission, 344)))
    vm.put(A + 0xE8, q(DESC + 8 + j * 924))
    vm.put(A + 0xF8, q(PLACE))
    vm.put(A + 0x8A3, b"\0")
    choose(vm, grade)
    level = resolve(vm, mission, r, stage, delta)
    vm.run(0x6F5C9B, 0x6F5CE8, rsi=PLACE, rdi=A, r13=0, r14=0)
    check(vm.peek(A + 0x8A3, 1) == bytes([int(bool(r[156] & 4))]), "actor selection flag")
    vm.run(0x6F60A8, rcx=A, rdx=0, r8=PLACE, r9=level)
    v = [vm.fp(OPPONENT + k) for k in range(0x378C, 0x37A4, 4)]
    flags = [
        (k, vm.peek(OPPONENT + k, size)) for k, size in ((0x378C, 24), (0x3779, 2), (0x37A4, 32))
    ]
    picked = vm.run(0x6F77F8, rdx=A)
    check(picked == 4, ("actor class", picked))
    group = picked if role is None else role
    stats = read_actor(vm, j, level, stage, group, flags + [(0, q(A))])
    marker = [
        vm.peek(OPPONENT + k, 1)[0]
        for k in (0x3779, 0x37A4, 0x37A5, 0x37A6, 0x37A7, 0x37B0, 0x37BB)
    ]
    return [j, m, level, group, marker, v, stats]
