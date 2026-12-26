"""Replay PC 3.1.1.0 scroll mission consumers with private inputs and a fake process.

Generate the fixture JSON with the protected installed_encounter test. This
research check never opens a process. Only pinned sections run, in Unicorn,
with no guest filesystem or OS. See the feature contract for stub boundaries.
"""

import argparse
import gc
import hashlib
import json
import struct
from pathlib import Path

from unicorn import Uc, UcError, UC_ARCH_X86, UC_HOOK_CODE, UC_MODE_64
from unicorn import x86_const as x86

BASE = 0x140000000
DATA = 0x200000000
SP = DATA + 0xF0000
ROOT = DATA + 0x1000
MANAGER = DATA + 0x2000
COPY = MANAGER + 0x2BF0
DESCRIPTOR = DATA + 0x7000
GROUPS = DATA + 0x8000
ENTRIES = DATA + 0x9000
ROW = DATA + 0xB000
SCHEDULER = DATA + 0xC000
QUEUE = DATA + 0xD000
TIMING = DATA + 0xE000
TASKS = DATA + 0x40000
HOLDER = DATA + 0x10000
RANK = DATA + 0x12000
OUT = DATA + 0x15000
ACTOR = DATA + 0x17000
STOP = DATA + 0x30000
GROWTH_HOLDER = DATA + 0x1C000
SHUTEN_ROW = DATA + 0x1D000
GROWTH_TABLE = 0x210000000
GROWTH_SHA = "78dcfaf0a0b83ddfdd2b4103746898a55be71e53b4bd1801516a69fd46673dfc"
SHUTEN_SHA = "80d09608d1e98e1896c3ee52cb57b798b73ab2c2493a8d454399bad736b73996"
MISSION = 0xCC96
SITE = 0x24C0AF1
VERSION = "3.1.1.0"
EXPECTED = {
    ".text": (0x1000, "4AB865C7F5BAB831EF6196812EA175033355F2B2A3D1B11CA8E995BD87E2B20C"),
    ".rdata": (0x3BF5000, "267DA7FEA79BCD63F8FB9E150D696061F7554908C33326765A60D6A9FE799506"),
}
RANK_SHA = "bbaa9d4401666adac679aeaae2202d84382749e76682892165943cb67f8b2b1b"
# Synthetic incoming group, with a different key, role and task number.
ORIGINAL_KEY = 0x1046E


def checked(path, digest):
    data = path.read_bytes()
    assert hashlib.sha256(data).hexdigest() == digest.lower(), path
    return data


def image(directory):
    manifest = json.loads((directory / "manifest.json").read_bytes())
    assert manifest["file_version_text"] == VERSION
    sections = {s["name"]: s for s in manifest["sections"]}
    for name, (rva, sha) in EXPECTED.items():
        section = sections[name]
        assert int(section["rva"], 16) == rva
        yield rva, checked(directory / section["filename"], sha)


class Replay:
    def __init__(self, sections, rank, sample):
        self.sample = sample
        u = self.u = Uc(UC_ARCH_X86, UC_MODE_64)
        u.mem_map(BASE, 0x5200000)
        for rva, data in sections:
            u.mem_write(BASE + rva, data)
        u.mem_map(DATA, 0x100000)
        address = sample["allocation"]
        assert sample["site"] == BASE + SITE and sample["counter"] == address + 4088
        assert len(sample["code"]) < 4088 and len(sample["patch"]) == 5
        u.mem_map(address, 4096)
        u.mem_write(address, bytes(sample["code"]))
        assert self.read(BASE + SITE, 5) == bytes.fromhex("E84A4F98FF")
        u.mem_write(BASE + SITE, bytes(sample["patch"]))
        if projection := sample["rank"]:
            address = projection["allocation"]
            assert len(projection["code"]) < 4088 and len(projection["patch"]) == 5
            u.mem_map(address, 4096)
            u.mem_write(address, bytes(projection["code"]))
            assert self.read(BASE + 0xDD3DCF, 5) == bytes.fromhex("410F297260")
            u.mem_write(BASE + 0xDD3DCF, bytes(projection["patch"]))
        if consumer := sample["combatant"]:
            address = consumer["allocation"]
            assert len(consumer["code"]) < 4088 and consumer["binding"] == address + 4088
            u.mem_map(address, 4096)
            u.mem_write(address, bytes(consumer["code"]))
            assert bytes(consumer["gate"]) == struct.pack("<Q", 1)
            u.mem_write(consumer["binding"] - 8, bytes(consumer["gate"]))
            assert self.read(BASE + 0x1E2A5BB, 5) == bytes.fromhex("E8D0B18CFE")
            assert len(consumer["patch"]) == 5
            u.mem_write(BASE + 0x1E2A5BB, bytes(consumer["patch"]))
        self.growth_checks = []
        self.lookup_inputs = []
        if consumer := sample["growth"]:
            address = consumer["allocation"]
            assert len(consumer["code"]) < 4088 and len(consumer["patch"]) == 5
            u.mem_map(address, 4096)
            u.mem_write(address, bytes(consumer["code"]))
            assert self.read(BASE + 0x315CB1, 5) == bytes.fromhex("8BCE418BF8")
            u.mem_write(BASE + 0x315CB1, bytes(consumer["patch"]))
        u.mem_map(GROWTH_TABLE, 0x40000)
        u.mem_write(GROWTH_TABLE, sample["table"])
        u.mem_write(SHUTEN_ROW, sample["shuten"])
        self.put(ROOT + 0x298, "Q", GROWTH_HOLDER)
        self.put(GROWTH_HOLDER, "Q", GROWTH_TABLE)
        self.put(GROWTH_HOLDER + 0x20, "I", 16)
        self.put(ROOT, "QQ", MANAGER, HOLDER)
        self.put(MANAGER + 0x48, "Q", HOLDER)
        self.put(BASE + 0x1E45AA6 + 0x2AABB8A, "Q", ROOT)
        self.put(BASE + 0x5880F8 + 0x4369548, "Q", ROOT)
        self.put(ROW + 0x43, "B", 1)
        self.put(HOLDER, "Q", RANK)
        self.rank = rank
        u.mem_write(RANK, rank)
        self.put(SCHEDULER + 0x38, "QQQ", QUEUE, QUEUE, QUEUE + 12 * 25)
        self.put(SCHEDULER + 0x50, "QQQ", TIMING, TIMING, TIMING + 28 * 5)
        self.registered = []
        self.store = {}
        self.started = []
        self.finished = 0
        self.allocated = []
        # Both verified enemy registrations use the same table. The installed
        # fixture checks flag 0x4000 is clear for each of these four actors.
        self.put(ROOT + 0x38, "QQ", DATA + 0x18000, DATA + 0x18000)
        self.put(DATA + 0x18000, "Q", DATA + 0x19000)
        self.put(DATA + 0x19004, "I", 1)
        self.lookups = []
        self.generated = []
        self.calls = []
        # Outside the measured span: services, secondary task decorators,
        # lookup of existing tasks, persistence, cleanup and scheduler globals.
        self.stubbed = {
            0x31569C, 0xA00918,
            0x1E0D280, 0x635CC, 0x1E0C690, 0x4A7630, 0xEF5350,
            0x4ADB98, 0x1FA31C, 0x21D304, 0x1E12838, 0xEF2A70, 0xC3E8F0,
            0x262B1C, 0x738028, 0x73986C, 0x89ABC8, 0x1E2FB04, 0x827D84,
            0x7394C0, 0x7395B4, 0x1E3FC1C, 0x1E46318, 0x1E35E50,
            0xB53B0, 0x1E1B65C, 0x1E2B9E4, 0x326FC0, 0xA905FC,
            0x1E371B0, 0x1E282CC, 0x1E28204, 0x1E28380, 0x1E29D5C,
        }
        u.hook_add(UC_HOOK_CODE, self.trace)

    def read(self, address, size):
        return bytes(self.u.mem_read(address, size))

    def put(self, address, fmt, *values):
        self.u.mem_write(address, struct.pack("<" + fmt, *values))

    def get(self, address, fmt="Q"):
        return struct.unpack("<" + fmt, self.read(address, struct.calcsize("<" + fmt)))

    def one(self, address, fmt="Q"):
        return self.get(address, fmt)[0]

    def ret(self, value=0):
        rsp = self.u.reg_read(x86.UC_X86_REG_RSP)
        self.u.reg_write(x86.UC_X86_REG_RAX, value)
        self.u.reg_write(x86.UC_X86_REG_RSP, rsp + 8)
        self.u.reg_write(x86.UC_X86_REG_RIP, self.one(rsp))

    def trace(self, u, address, _size, _user):
        pc = address - BASE
        if pc in self.stubbed:
            self.ret()
        elif pc == 0x315CB6:
            self.lookup_inputs.append((u.reg_read(x86.UC_X86_REG_RDX), u.reg_read(x86.UC_X86_REG_R8D)))
        elif pc == 0x327F88:
            self.ret(1)  # neutralize additional max-HP decorators
        elif pc in (0x69A53C, 0x69A6B0, 0x69A4A8, 0x6172AC):
            factor = 1.3 if pc == 0x69A53C else 1.0
            u.reg_write(x86.UC_X86_REG_XMM0, struct.unpack("<I", struct.pack("<f", factor))[0])
            self.ret()
        elif pc == 0x23731E4:
            # Leave the synthetic original roster and terrain in place.
            self.generated.append(tuple(u.reg_read(reg) for reg in (
                x86.UC_X86_REG_CL, x86.UC_X86_REG_DL, x86.UC_X86_REG_R8D)))
            assert self.one(u.reg_read(x86.UC_X86_REG_RSP) + 0x30) == DESCRIPTOR
            self.ret()
        elif pc == 0x21D560:
            self.lookups.append(u.reg_read(x86.UC_X86_REG_EDX))
            self.ret(0)
        elif pc in (0x1E244C4, 0x1E24480):
            # Private substitutes for the two typed CRT allocation calls.
            # Keep the native vector growth, deep-copy and size accounting.
            count = u.reg_read(x86.UC_X86_REG_RDX)
            assert 1 <= count <= 5
            if pc == 0x1E244C4:
                assert not self.allocated
                self.ret(GROUPS)
            else:
                assert self.allocated
                self.ret(ENTRIES + (len(self.allocated) - 1) * 0x100)
            self.allocated.append(count)
        elif pc == 0x737FA8:
            self.finished += 1
            self.ret()
        elif pc == 0x1DF9590:
            vector = u.reg_read(x86.UC_X86_REG_RCX)
            value = self.one(u.reg_read(x86.UC_X86_REG_R8), "I")
            scratch = DATA + 0x1E000
            assert not self.one(vector)
            self.put(scratch, "I", value)
            self.put(vector, "QQQ", scratch, scratch + 4, scratch + 128)
            self.ret(scratch)
        elif pc == 0x1E068D0:
            handle = u.reg_read(x86.UC_X86_REG_RCX)
            self.put(handle, "QQ", 0, 0)
            self.ret(handle)
        elif pc == 0x1E45A40:
            assert u.reg_read(x86.UC_X86_REG_RSP) % 16 == 8
            self.calls.append(u.reg_read(x86.UC_X86_REG_RDX))
        elif pc == 0x5878B8:
            self.ret(ROW)
        elif pc == 0xC41860:
            dst = u.reg_read(x86.UC_X86_REG_RCX)
            src = u.reg_read(x86.UC_X86_REG_RDX)
            size = u.reg_read(x86.UC_X86_REG_R8)
            assert size <= 0x400
            u.mem_write(dst, self.read(src, size))
            self.ret(dst)
        elif pc == 0x15FEA4:
            self.put(u.reg_read(x86.UC_X86_REG_RCX), "QQQ", 0, 0, 0)
            self.ret()
        elif pc == 0x637C4:
            self.ret(self.store[u.reg_read(x86.UC_X86_REG_EDX)])
        elif pc == 0x73935C:
            self.started.append(self.one(u.reg_read(x86.UC_X86_REG_RCX) + 0x20, "I"))
        elif pc == 0x1E2299C:
            task = u.reg_read(x86.UC_X86_REG_RDX)
            spawn, mission, key = self.get(task + 0x20, "III")
            assert (spawn, key) == self.get(task + 0x80, "II")
            assert key == u.reg_read(x86.UC_X86_REG_R8)
            self.registered.append((spawn, key, mission, self.one(task + 0x94, "B")))
            assert spawn not in self.store
            self.store[spawn] = TASKS + len(self.store) * 0x200
            u.mem_write(self.store[spawn], self.read(task, 0x190))
            self.ret()  # No external side effects or post-insert decorators.

    def run(self, start, stop=STOP, *, inside=False, **regs):
        rsp = SP if inside else SP - 8
        if not inside:
            self.put(rsp, "Q", stop)
        self.u.reg_write(x86.UC_X86_REG_RSP, rsp)
        for reg, value in regs.items():
            self.u.reg_write(getattr(x86, "UC_X86_REG_" + reg.upper()), value)
        try:
            self.u.emu_start(BASE + start, stop, timeout=3_000_000, count=150_000)
        except UcError as exc:
            pc = self.u.reg_read(x86.UC_X86_REG_RIP) - BASE
            raise RuntimeError(f"native replay failed at {pc:#x}") from exc
        assert self.u.reg_read(x86.UC_X86_REG_RIP) == stop, "instruction or time budget"

    def prepare(self, mismatch, reuse):
        s = dict(self.sample, mission=MISSION)
        if mismatch == "disarmed":
            self.put(s["combatant"]["binding"] - 8, "Q", 0)
        elif mismatch:
            s[mismatch] ^= 1
        self.put(BASE + 0x4EBFD50, "IHBB", s["seed"], 1000, s["revision"], s["difficulty"])
        src = DESCRIPTOR + 0x80
        self.put(DESCRIPTOR, "QQQ", src, src + 40, src + 40)
        self.put(src, "QQQ", src + 80, src + 100, src + 100)
        self.put(src + 80, "IIIHBBB", 3123, ORIGINAL_KEY, 0, 0, 2, 0, 0)
        self.put(DESCRIPTOR + 0x18, "HHHBB", 1, 2, 3, s["mode"], s["terrain"])
        self.put(DESCRIPTOR + 0x28, "IIII", 1000, 750, s["difficulty"], s["seed"])
        replacing = s["waves"] and not mismatch
        waves = s["waves"] if replacing else [[ORIGINAL_KEY]]
        if reuse:
            # Pre-existing, disjoint native vectors avoid a dependency on the CRT heap.
            end = GROUPS + 40 * len(waves)
            self.put(COPY, "QQQ", GROUPS, end, end)
            for i, wave in enumerate(waves):
                start = ENTRIES + 0x100 * i
                end = start + 20 * len(wave)
                self.put(GROUPS + i * 40, "QQQ", start, end, end)
        return s, waves, (3000 if replacing else 3123)

    def baseline_curve(self, raw):
        """Control using the same lookup and ordinary terminal row without the projection."""
        self.run(0x586608, rcx=HOLDER, rdx=OUT, r8=raw)
        assert self.read(OUT, 144) == self.rank[-144:]
        assert self.get(OUT + 0x58, "HH") == (2600, 2350)
        return [2600, 2350]

    def spawn(self, task, expected, actor=ACTOR):
        """Original argument loads, emitted consumer, isolated native assignment and return."""
        self.run(0x1E2A5A1, BASE + 0x6F5790, inside=True, rdi=actor, rbx=task)
        u = self.u
        assert tuple(u.reg_read(reg) for reg in (
            x86.UC_X86_REG_RCX, x86.UC_X86_REG_RDX, x86.UC_X86_REG_R8, x86.UC_X86_REG_R9D
        )) == (actor, task, 0, expected)
        assert u.reg_read(x86.UC_X86_REG_RSP) == SP - 8
        # The rest of the initializer requires real actor assets. Check the
        # call/return and the native positive-level branch separately.
        resume = self.one(SP - 8)
        self.run(0x6F57BA, BASE + 0x6F57C6, inside=True)
        assert u.reg_read(x86.UC_X86_REG_R12D) == expected
        assert self.sample["combatant"]["allocation"] <= resume < self.sample["combatant"]["binding"]
        self.run(resume - BASE, BASE + 0x1E2A5C0, inside=True, rax=77)
        assert u.reg_read(x86.UC_X86_REG_RSP) == SP and u.reg_read(x86.UC_X86_REG_RAX) == 77
        self.run(0x6F5D66, BASE + 0x6F5D8A, rdi=actor, rax=1)
        assert self.one(actor + 0x834, "I") == expected

    def stats(self, actor, expected, full):
        """One 315898 rebuild with a fixed Shuten row and a controlled 1.3 HP factor."""
        stats = self.one(actor + 0x3A0)
        panel = stats + 0x25A8
        self.put(stats, "Q", actor)
        self.put(stats + 0x18, "Q", SHUTEN_ROW)
        self.put(panel + 8, "Q", stats)
        self.put(panel + 0x7C0, "Q", 1)  # skip the unrelated allocator
        self.lookup_inputs = []
        self.run(0x315898, BASE + 0x3159BF, rcx=panel)
        effective = expected if full else expected & 0xFFFF
        inputs = self.lookup_inputs
        assert [n for n, _ in inputs] == [2, 10 if self.one(SHUTEN_ROW + 0x80, "I") else 11, *([3] * 6), 4], inputs
        assert all(v == (effective if n in (2, 3, 4) else expected & 0xFFFF) for n, v in inputs), inputs
        self.run(0x25893C, rcx=stats)
        hp = self.one(stats + 0x50)
        assert self.one(panel + 0x18, "I") == hp
        assert self.one(stats + 0x34, "I") == expected

        def f32(value):
            return struct.unpack("<f", struct.pack("<f", value))[0]

        def scaled(column, base, slope):
            row = min(effective, 3533)
            index = GROWTH_TABLE + 8 + row * 64 + 4 * column
            value = self.one(index, "I")
            if effective > row:
                value += (effective - row) * (value - self.one(index - 64, "I"))
            return base + int(f32(f32(value * f32(0.001)) * slope))

        assert hp == int(f32(scaled(2, 0, 20000) * f32(1.3))), (expected, effective, hp)
        attack = scaled(3, 100, 1300)
        defense = scaled(4, 195, 1000)
        assert all(self.get(panel + 0x24 + 64 * i, "II") == (attack, attack) for i in range(6))
        assert self.one(panel + 0x1C8, "I") == defense, (self.one(panel + 0x1C8, "I"), defense, expected)
        if effective in (1010, 38106):
            assert hp == {1010: 289562, 38106: 4153239}[effective]
        return dict(raw=expected, effective=effective, hp=hp, attack=attack, defense=defense)

    def check_combatants(self, tasks, raw, mismatch):
        slot = self.sample["combatant"]["binding"]
        assert self.one(slot) == (0 if mismatch and mismatch != "disarmed" else GROUPS)
        ranks = self.sample["actor_ranks"]
        full = bool(self.sample["growth"]) and not mismatch
        for i, (number, key, _, _) in enumerate(tasks):
            actor = DATA + 0x50000 + 0x5000 * i
            projected = (ranks[i] or raw) if not mismatch else raw
            self.put(actor + 0x3A0, "Q", actor + 0x800)
            self.put(actor, "I", key << 4)
            self.spawn(self.store[number], projected, actor)
            result = self.stats(actor, projected, full)
            if result not in self.growth_checks:
                self.growth_checks.append(result)
        if mismatch:
            return raw
        if full:
            first = next(i for i, r in enumerate(ranks) if r and r > 65535)
            bound = DATA + 0x50000 + 0x5000 * first
            extreme = ranks[first]
            # A cloned actor with the same key and rank does not belong to
            # the published vector. An unrelated call to the same table
            # also keeps its own argument, even if R12 and R14 happen to match.
            self.put(ACTOR, "I", self.one(bound, "I"))
            self.put(ACTOR + 0x834, "I", extreme)
            self.stats(ACTOR, extreme, False)
            for address, fmt, wrong in [
                (slot, "Q", 0), (slot, "Q", GROUPS + 40), (COPY + 0x48, "B", 0),
                (COPY + 0x34, "I", self.sample["seed"] ^ 1), (bound, "I", 7 << 4),
            ]:
                original = self.one(address, fmt)
                self.put(address, fmt, wrong)
                self.stats(bound, extreme, False)
                self.put(address, fmt, original)
            self.stats(bound, extreme, True)
            for column in (0, 1, 2, 3, 4):
                self.run(0x315C90, rcx=GROWTH_HOLDER, rdx=column, r8=extreme & 65535, r12=extreme, r14=bound + 0x800)
                assert self.lookup_inputs[-1] == (column, extreme & 65535)
            self.run(0x3142EC, rcx=extreme, rdx=20000, r12=extreme, r14=bound + 0x800)
            assert self.lookup_inputs[-1] == (2, extreme & 65535)
        self.put(ACTOR, "I", tasks[-1][1] << 4)
        # Independent misses on a real registered task, including underflow,
        # the active roster association, actor key and descriptor identity.
        task = self.store[tasks[-1][0]]
        for address, fmt, wrong in [
            (slot, "Q", 0), (slot, "Q", GROUPS + 40), (COPY + 0x48, "B", 0),
            (COPY + 0x1E, "B", self.sample["mode"] ^ 1), (COPY + 0x1F, "B", self.sample["terrain"] ^ 1),
            (COPY + 0x30, "B", self.sample["difficulty"] ^ 1), (COPY + 0x34, "I", self.sample["seed"] ^ 1),
            (task + 0x20, "I", 2999), (task + 0x24, "I", MISSION - 1),
            (task + 0x80, "I", 3501), (task + 0x84, "I", 7), (ACTOR, "I", 7 << 4),
        ]:
            original = self.one(address, fmt)
            self.put(address, fmt, wrong)
            self.spawn(task, raw)
            self.put(address, fmt, original)
        for number in (2999, 3000 + len(tasks)):
            for offset in (0x20, 0x80):
                self.put(task + offset, "I", number)
            self.spawn(task, raw)
        for offset in (0x20, 0x80):
            self.put(task + offset, "I", tasks[-1][0])
        self.spawn(task, projected)
        # The game's narrow query at 6F6209 is *not* the combatant's level.
        # Assert the entire terminal row, including every attribute coefficient.
        self.run(0x6F6209, BASE + 0x6F6216, inside=True, r15=ROOT, rdx=OUT, r9=projected)
        narrow = self.read(OUT, 144)
        if projected & 65535 > 2600 and projected != raw:
            assert narrow == self.rank[-144:]
        self.run(0x1E30764, rcx=projected)
        assert self.u.reg_read(x86.UC_X86_REG_AX) == struct.unpack_from("<H", narrow, 0x60)[0]
        assert self.get(COPY + 0x28, "II") == (raw, raw - 250)
        # Stop disarms all readers first. Reusing the same vector, task and
        # actor must not bring the override back after a partial restore.
        self.put(slot - 8, "Q", 0)
        self.spawn(task, raw)
        if full:
            self.stats(bound, extreme, False)
        return projected

    def check(self, mismatch=None, reuse=False):
        s, waves, first = self.prepare(mismatch, reuse)
        before = self.read(DESCRIPTOR, 0x100)
        expected = (s["difficulty"], s["revision"], s["seed"])
        # The scene loader calls the independent terrain selector with the
        # original mission input before the descriptor registration site.
        self.run(0x24BE614, BASE + 0x2373D14, rdx=BASE + 0x4EBFD50, r8=0)
        assert tuple(self.u.reg_read(reg) for reg in (
            x86.UC_X86_REG_CL, x86.UC_X86_REG_DL, x86.UC_X86_REG_R8D)) == expected
        assert not self.calls and not self.one(s["counter"])
        if mismatch and s["combatant"]:
            self.put(s["combatant"]["binding"], "Q", GROUPS)  # stale matched entry
        self.put(DESCRIPTOR + 0x28, "IIII", 0, 0, 0, 0)
        self.run(0x24C0ACF, BASE + SITE + 5, inside=True, rbp=DESCRIPTOR + 0x19,
                 rdi=s["mission"], r12=0)
        assert self.generated == [expected]
        assert self.u.reg_read(x86.UC_X86_REG_RSP) == SP
        assert len(self.calls) == 1 and (self.calls[0] == DESCRIPTOR) == bool(mismatch)
        assert self.one(s["counter"]) == int(not mismatch)
        assert before == self.read(DESCRIPTOR, 0x100)
        assert self.read(COPY + 24, 16) == before[24:40]
        assert self.read(COPY + 48, 8) == before[48:56]
        raw, shown = self.get(COPY + 40, "II")
        level = s["level"] if not mismatch else None
        assert (raw, shown) == ((level + 250, level) if level else (1000, 750))
        begin, end = self.get(COPY, "QQ")
        assert begin == GROUPS and end == GROUPS + len(waves) * 40
        tasks, schedule = [], []
        for i, wave in enumerate(waves):
            entries, last = self.get(begin + 40 * i, "QQ")
            assert entries == ENTRIES + i * 0x100 and last == entries + 20 * len(wave)
            for j, key in enumerate(wave):
                spawn = first + len(tasks)
                assert self.get(entries + 20 * j, "II") == (spawn, key)
                tasks.append((spawn, key, s["mission"], s["terrain"]))
                schedule.append((spawn, i + 1))
        assert self.allocated == ([] if reuse else [len(waves), *map(len, waves)])
        assert self.lookups == [key for wave in waves for key in wave]
        assert self.registered == tasks
        self.put(ACTOR + 0x3A0, "Q", ACTOR + 0x800)
        actor_raw = self.check_combatants(tasks, raw, mismatch) if s["combatant"] else raw
        self.run(0x1E3D69C, rcx=SCHEDULER, rdx=COPY, r8=s["terrain"], r9=ROW)
        assert self.one(SCHEDULER + 0x40) == QUEUE + 12 * len(tasks)
        assert [self.get(QUEUE + 12 * k, "I4xB") for k in range(len(tasks))] == schedule
        assert self.one(SCHEDULER + 0x58) == TIMING + 28 * len(waves)
        assert self.one(SCHEDULER + 2, "B") == 1
        for task in self.store.values():
            self.run(0x6F6680, rcx=task)
            assert self.u.reg_read(x86.UC_X86_REG_AL) == int(s["all_wraith"] and not mismatch)
        # Drive the native wait, launch and advance states. The only defeat
        # signal here is the task's no-actor completion flag. No actor, combat,
        # camera, network, rewards or completion callback is emulated.
        for wave in range(1, len(waves) + 1):
            assert self.one(SCHEDULER + 2, "B") == wave
            assert self.one(SCHEDULER + 16, "I") == 1, self.read(SCHEDULER, 48)
            delay = self.one(TIMING + 28 * (wave - 1), "f")
            if not mismatch and s["waves"]:
                assert delay == s["delays"][wave - 1], (delay, s["delays"])
            if delay > 1:
                self.run(0x738AE0, rcx=SCHEDULER, xmm1=0x3F800000)
                assert self.one(SCHEDULER + 16, "I") == 1
            self.run(0x738AE0, rcx=SCHEDULER, xmm1=0x44800000)
            assert self.one(SCHEDULER + 16, "I") == 2
            self.run(0x7390C0, rcx=SCHEDULER, xmm1=0x3F800000)
            step = s["interval"] if not mismatch else 0
            if step:
                for j in range(1, len(waves[wave - 1])):
                    assert self.one(SCHEDULER + 16, "I") == 2
                    assert self.started == [spawn for spawn, w in schedule if w < wave] + [
                        spawn for spawn, w in schedule if w == wave][:j]
                    delta = struct.unpack("<I", struct.pack("<f", step))[0]
                    self.run(0x7390C0, rcx=SCHEDULER, xmm1=delta)
            assert self.started == [spawn for spawn, w in schedule if w <= wave]
            assert self.one(SCHEDULER + 16, "I") == 3
            self.run(0x738C04, rcx=SCHEDULER, xmm1=0x3F800000)
            assert self.finished == 0 and self.one(SCHEDULER + 2, "B") == wave
            for spawn, current in schedule:
                if current == wave:
                    self.put(self.store[spawn] + 0x11B, "B", 1)
            self.run(0x738C04, rcx=SCHEDULER, xmm1=0x3F800000)
        assert self.finished == 1
        assert all(self.one(task + 0x112, "B") == 1 for task in self.store.values())
        self.run(0x5880CC, rcx=OUT)
        assert self.one(OUT, "H") == raw
        self.put(ACTOR + 0x3A0, "Q", ACTOR + 0x800)
        # Isolated positive-level branch of 6F5790. The actor object and the
        # intermediate argument are synthetic. The actual store is native.
        self.run(0x6F5D66, BASE + 0x6F5D8A, rdi=ACTOR, r12=raw, rax=1)
        assert self.one(ACTOR + 0x834, "I") == raw
        self.run(0x586608, rcx=HOLDER, rdx=OUT, r8=raw)
        curve = self.get(OUT + 0x58, "HH")
        assert curve == (raw, shown), curve
        if level:
            result = self.read(OUT, 144)
            terminal = self.rank[-144:]
            assert result[:88] == terminal[:88] and result[92:] == terminal[92:]
        if level and level > 2350:
            # Repeat queries, a different level, inactive mission, moved
            # manager, distinct table and every identity field independently.
            self.run(0x586608, rcx=HOLDER, rdx=OUT, r8=raw)
            assert self.read(OUT, 144) == result
            self.run(0x586608, rcx=HOLDER, rdx=OUT, r8=raw + 1)
            assert self.read(OUT, 144) == terminal
            for ptr in (COPY + 30, COPY + 31, COPY + 40, COPY + 44, COPY + 48,
                        COPY + 52, MANAGER + 0x2C38, ROOT + 8, ROOT):
                saved = self.one(ptr, "B")
                self.put(ptr, "B", saved ^ 1)
                self.run(0x586608, rcx=HOLDER, rdx=OUT, r8=raw)
                assert self.read(OUT, 144) == terminal, hex(ptr)
                self.put(ptr, "B", saved)
            self.u.mem_write(RANK + 0x8000, self.rank)
            self.put(HOLDER + 0x200, "Q", RANK + 0x8000)
            self.run(0x586608, rcx=HOLDER + 0x200, rdx=OUT, r8=raw)
            assert self.read(OUT, 144) == terminal
        assert self.read(GROWTH_TABLE, len(s["table"])) == s["table"]
        assert self.read(SHUTEN_ROW, len(s["shuten"])) == s["shuten"]
        assert self.read(RANK, len(self.rank)) == self.rank
        return dict(case=s["name"], mismatch=mismatch, tasks=len(tasks), activated=len(self.started), waves=list(map(len, waves)),
                    fixed_row_checks=self.growth_checks,
                    rank=raw, recommended=shown, last_actor_raw=actor_raw, curve=curve, finished=self.finished, interval=step, reuse=reuse, matched=not mismatch)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sections", type=Path)
    parser.add_argument("fixtures", type=Path)
    parser.add_argument("rank_table", type=Path)
    parser.add_argument("--editor", action="store_true", help="Require the four browser-to-host receipt cases")
    args = parser.parse_args()
    if not __debug__:
        raise RuntimeError("Verification requires Python assertions")
    sections = list(image(args.sections))
    rank = checked(args.rank_table, RANK_SHA)
    results = []
    table = checked(args.fixtures / "growth.private.bin", GROWTH_SHA)
    shuten = checked(args.fixtures / "shuten.private.bin", SHUTEN_SHA)
    baseline = {}
    cases = ["tokugawa", "wraith", "stagger", "reinforcements", "mixed", "terminal", "above", "level", "extreme", "extreme-swarm"]
    cases += ["full-duel", "full-swarm", "full-mixed"]
    if args.editor:
        cases += ["editor-fill", "editor-mix", "editor-shuffle", "editor-level"]
    for name in cases:
        sample = json.loads((args.fixtures / f"mission-{name}.json").read_bytes())
        sample.update(table=table, shuten=shuten)
        assert sample["name"] == name
        results.append(Replay(sections, rank, sample).check())
        results.append(Replay(sections, rank, sample).check(reuse=True))
        if sample["rank"] and name in ("above", "level", "tokugawa"):
            raw = sample["level"] + 250
            control = Replay(sections, rank, dict(sample, rank=None))
            baseline[raw] = control.baseline_curve(raw)
            del control
        if name in ("extreme", "full-duel"):
            results.append(Replay(sections, rank, sample).check("disarmed"))
        if name in ("tokugawa", "extreme", "full-duel"):
            for mismatch in ("mission", "seed", "difficulty", "mode", "terrain", "revision"):
                results.append(Replay(sections, rank, sample).check(mismatch))
        # The instruction callback keeps its emulator alive in a reference cycle.
        gc.collect()
    print(json.dumps({"version": VERSION, "baseline": baseline, "cases": results}))


if __name__ == "__main__":
    main()
