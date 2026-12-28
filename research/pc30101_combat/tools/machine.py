"""Bounded x64 arithmetic fixtures. Pinned bytes are only ever interpreted by Unicorn."""

import struct
from collections import Counter
from dataclasses import dataclass

import unicorn as u
from lab import Archive, Image, check, digest, f32, i32, p32, u16, u32
from unicorn import x86_const

END = 0x70000000
STACK = 0x60000000
MANAGER = 0x20000000
RANK = 0x21000000
PLAYER = 0x22000000
HANDLE = 0x22100000
STATE = 0x23000000
ACTOR = 0x24000000
BANK = 0x25000000
STORE = 0x26000000
PACKET = 0x27000000
NODE = 0x28000000
TLS = 0x29000000
SCRATCH = 0x2A000000
CURVE = 0x31000000
LINE = 0x31200000
GROUP = 0x31400000
CLAN = 0x31600000
TIER = 0x31800000


def reg(name):
    return getattr(x86_const, "UC_X86_REG_" + name.upper())


def q(n):
    return struct.pack("<Q", n & 0xFFFFFFFFFFFFFFFF)


def f(n):
    return struct.pack("<f", n)


def fl(n):
    return f32(f(n))


def bits(n):
    return u32(f(n))


def rounded(a, b, t):
    return fl(fl(fl(b - a) * fl(t)) + a)


def same(a, b, label):
    check(f(a) == f(b), f"{label}: got {a:.10g}, expected {b:.10g}")


def page(addr):
    return addr & ~4095


def indexed(rows, base, key):
    return b"".join(
        q(base + i * len(row)) for i, row in sorted(enumerate(rows), key=lambda pair: key(pair[1]))
    )


@dataclass(frozen=True)
class Scope:
    start: int
    end: int
    label: str


class ContextError(ValueError):
    """An unmapped read, write or out-of-scope computational path."""


class Lab:
    def __init__(self, image=None, archive=None):
        self.image = image or Image()
        self.ar = archive or Archive()
        self.uc = u.Uc(u.UC_ARCH_X86, u.UC_MODE_64)
        self.code_pages = set()
        self.pages = set()
        self.globals = {}
        self.scope = []
        self.history = []
        self.totals = Counter()
        self.error = None
        self.last = None
        self.reg_set("mxcsr", 0x1F80)
        self.reg_set("gs_base", TLS)
        self.start_state = self.uc.context_save()
        self.buffer(STACK - 0x10000, 0x20000)
        for a, n in [
            (MANAGER, 0x2000),
            (RANK, 0x25000),
            (PLAYER, 0x10000),
            (HANDLE, 0x1000),
            (STATE, 0x10000),
            (ACTOR, 0x10000),
            (BANK, 0x4000),
            (STORE, 0x10000),
            (PACKET, 0x4000),
            (NODE, 0x20000),
            (TLS, 0x3000),
            (SCRATCH, 0x20000),
        ]:
            self.buffer(a, n)
        self.put(TLS + 0x58, q(TLS + 0x1000))
        self.put(TLS + 0x1000, q(TLS + 0x2000))
        self.constant(0x4F19DE8, p32(0), "initialized bank accessor state")
        self.constant(0x48F1630, q(MANAGER), "parameter manager")
        self.constant(0x48F1670, q(RANK), "clan fixture")
        self.constant(0x4900010, q(0), "no clock object, no elapsed bonus")
        self.constant(0x4EBA0E0, q(HANDLE), "synthetic active player")
        self.constant(0x47ECF30, q(0x1234ABCD5678), "consistent synthetic frame sentinel")
        self.put(HANDLE, q(PLAYER))
        self.put(STATE + 8, q(ACTOR))
        self.put(STATE + 0x7C0, q(BANK))
        self.put(STATE + 0x7D8, q(STORE))
        self.put(STORE + 8, q(ACTOR))
        self.put(ACTOR + 0x3A0, q(ACTOR))
        self.const_min = self.image.sections[".rdata"][0]
        self.const_max = self.const_min + len(self.image.sections[".rdata"][1])
        self.map_data()
        self.enable_common()
        self.uc.hook_add(u.UC_HOOK_BLOCK, self.on_block)
        self.uc.hook_add(u.UC_HOOK_MEM_INVALID, self.invalid)
        self.uc.hook_add(u.UC_HOOK_MEM_READ, self.read_global, begin=self.const_max, end=0x06000000)
        self.spans = {}
        self.tracking = False
        self.watch = []
        self.uc.hook_add(u.UC_HOOK_MEM_WRITE, self.writes, begin=BANK, end=BANK + 0x3FFF)
        self.uc.hook_add(u.UC_HOOK_MEM_WRITE, self.writes, begin=ACTOR + 0x590, end=ACTOR + 0x4590)

    def writes(self, uc, access, addr, size, value, _):
        if self.tracking:
            zone, offset = ("D", addr - BANK) if addr >= BANK else ("A", addr - ACTOR - 0x590)
            self.watch.append(
                (zone, offset, size, value & ((1 << (8 * size)) - 1), self.reg_get("rip"))
            )

    def map_data(self):
        addr, data = self.image.sections[".rdata"]
        n = page(len(data) + 4095)
        check(page(addr) == addr, "rdata alignment")
        self.uc.mem_map(addr, n, u.UC_PROT_READ)
        self.put(addr, data)
        for base, offset, oid, size, key in [
            (CURVE, 0x718, 1333, 84, lambda b: (u16(b, 80), i32(b, 4))),
            (LINE, 0x720, 228, 12, lambda b: (u16(b, 8), i32(b, 0))),
        ]:
            rows = self.ar.rows(oid, size)
            self.buffer(base, 0x100000)
            self.put(base + 0x1000, b"".join(rows))
            arr = indexed(rows, base + 0x1000, key)
            self.put(base + 0x90000, arr)
            self.put(base + 0x18, q(base + 0x90000) + q(base + 0x90000 + len(arr)))
            self.put(MANAGER + offset, q(base))
        self.resource(CLAN, 0x758, self.ar[1365], 152, 4, 4, 127)
        self.resource(GROUP, 0xA8, self.ar[329], 112, 12, 2, 4099)

    def resource(
        self, base, manager_at, data, size, offset, key_size, capacity, include_zero=False
    ):
        check(len(data) < 0x19F000 and capacity <= 0xA000, "resource arena")
        self.buffer(base, 0x200000)
        self.put(base + 0x1000, data)
        self.put(base, q(base + 0x1000))
        self.put(base + 0x20, q(base + 0x1A0000))
        self.put(MANAGER + manager_at, q(base))
        self.put(base + 0x1A0004, p32(0xFFFFFFFF))
        self.put(base + 0x1A0008, q(base + 0x1B0000) + q(base + 0x1B0000 + 8 * capacity))
        slots = [None] * capacity
        self.slot_rows = {}
        for j in range(u32(data, 4)):
            off = 8 + j * size + offset
            key = int.from_bytes(data[off : off + key_size], "little")
            if key == 0 and not include_zero:
                continue
            check(key not in self.slot_rows, f"ambiguous resource {key:x}")
            self.slot_rows[key] = j
            a = 9 * key & 0x7FFFFFFF
            a ^= a >> 11
            a = ((a << 15) + a + (key >> 16)) & 0x7FFFFFFF
            slot = a % capacity
            while slots[slot] is not None:
                slot = (slot + 1) % capacity
            slots[slot] = p32(key) + p32(j)
        self.put(base + 0x1B0000, b"".join(x or b"\xff" * 8 for x in slots))

    def enable_common(self):
        for addr in [
            0x716BE4,
            0x716D4C,
            0x230D83C,
            0x6FD6F8,
            0x2491D94,
            0x2491E44,
            0x249158C,
            0x2B83050,
            0x3461F4,
            0x792494,
            0x1AF7648,
            0x317F58,
            0x3181A8,
            0x31823C,
            0x203164,
            0x6FDB28,
            0x1BDE6BA,
            0x356014,
            0x230CDFC,
            0x59A4A4,
            0x716B38,
            0x1BE6F70,
            0x25078D4,
        ]:
            self.allow(addr)
        for start, end, label in [
            (0xDD7D60, 0xDD7DF0, "linear upper bound"),
            (0xDD7DF0, 0xDD7E84, "matrix lower bound"),
            (0x6A50C, 0x6A538, "float clamp"),
            (0xC3E8F0, 0xC3E905, "normal frame verification"),
            (0x59C114, 0x59C139, "factor pair"),
            (0x24919D8, 0x2491A18, "contribution rank"),
            (0x2B83018, 0x2B8304F, "selected contribution entry"),
            (0x3462A0, 0x3462B4, "clock lookup"),
            (0x792474, 0x792491, "clan row"),
            (0x7924F0, 0x79250F, "clan slot"),
            (0x11818A8, 0x11818BC, "current clan"),
            (0xD11428, 0xD11447, "group slot"),
            (0x3181F8, 0x31823B, "style input store"),
            (0x315EDC, 0x315F0A, "style count store"),
            (0x3182E0, 0x318351, "threshold index"),
            (0x5F4398, 0x5F43A4, "signed maximum"),
            (0x356058, 0x356076, "leftmost child"),
            (0x319369, 0x3193AD, "selected clan effects"),
            (0x317719, 0x31775C, "group dispatch loop"),
            (0x69FFE9, 0x6A003A, "positive effect term"),
            (0x6A0D17, 0x6A0D54, "shared equipment merge"),
        ]:
            self.allow(start, end, label)

    def allow(self, start, end=None, label=None):
        end = end or self.image.fn[start]
        check(self.image.lo <= start < end <= self.image.hi, "code extent")
        if hasattr(self, "spans"):
            self.spans = {key: ok for key, ok in self.spans.items() if ok}
        self.scope.append(Scope(start, end, label or hex(start)))
        for p in range(page(start), page(end - 1) + 4096, 4096):
            if p not in self.code_pages:
                self.uc.mem_map(p, 4096, u.UC_PROT_READ | u.UC_PROT_EXEC)
                self.put(p, self.image.at(p, 4096))
                self.code_pages.add(p)

    def buffer(self, a, n):
        first, end = page(a), page(a + n - 1) + 4096
        span = range(first, end, 4096)
        if self.pages.isdisjoint(span):
            self.uc.mem_map(first, end - first, u.UC_PROT_READ | u.UC_PROT_WRITE)
            self.pages.update(span)
        else:
            for p in span:
                if p not in self.pages:
                    self.uc.mem_map(p, 4096, u.UC_PROT_READ | u.UC_PROT_WRITE)
                    self.pages.add(p)

    def constant(self, addr, data, name):
        self.buffer(addr, len(data))
        self.put(addr, data)
        self.globals[addr] = (len(data), name)
        self.uc.mem_protect(page(addr), 4096, u.UC_PROT_READ)

    def put(self, addr, data):
        self.uc.mem_write(addr, bytes(data))

    def peek(self, addr, n):
        return bytes(self.uc.mem_read(addr, n))

    def val(self, addr):
        return u32(self.peek(addr, 4))

    def fp(self, addr):
        return f32(self.peek(addr, 4))

    def reg_get(self, name):
        return self.uc.reg_read(reg(name))

    def reg_set(self, name, value):
        self.uc.reg_write(reg(name), value)

    def xmm(self, n=0):
        return f32(p32(self.reg_get("xmm" + str(n)) & 0xFFFFFFFF))

    def on_block(self, uc, address, size, _):
        self.history.append(address)
        key = address, size
        if key not in self.spans:
            self.spans[key] = any(
                s.start <= address and address + size <= s.end for s in self.scope
            )
        if not self.spans[key]:
            self.error = f"out of scope {address:x}+{size:x}"
            uc.emu_stop()

    def read_global(self, uc, access, addr, size, value, _):
        if addr not in self.globals or self.globals[addr][0] != size:
            self.error = f"unbound global {addr:x}+{size}"
            uc.emu_stop()

    def invalid(self, uc, access, addr, size, value, _):
        self.error = f"unmapped access {access} {addr:x}+{size}"
        return False

    def run(self, start, end=END, limit=40000, stack=None, frame=None, stop_sp_delta=0, **regs):
        self.uc.context_restore(self.start_state)
        self.history = []
        self.watch = []
        self.error = None
        sp = (STACK - 8 if end == END else STACK) if stack is None else stack
        self.put(sp - 0x1000, bytes(0x1800))
        self.reg_set("rsp", sp)
        if end == END:
            self.put(sp, q(END))
        for offset, blob in (frame or {}).items():
            self.put(sp + offset, blob)
        for name, value in regs.items():
            self.reg_set(name, bits(value) if isinstance(value, float) else value)
        try:
            self.uc.emu_start(start, end, count=limit)
        except u.UcError as exc:
            self.error = self.error or str(exc)
        ip = self.reg_get("rip")
        if self.error or ip != end:
            path = " ".join(hex(x) for x in self.history[-12:])
            raise ContextError(f"{start:x} {self.error or 'limit'} at {ip:x}; {path}")
        check(
            self.reg_get("rsp") == sp + (8 if end == END else stop_sp_delta),
            f"unbalanced frame {start:x}",
        )
        self.totals[hex(start)] += 1
        return self.reg_get("eax")

    def receipt(self):
        return dict(
            unicorn=u.__version__,
            capstone=__import__("capstone").__version__,
            ranges=[
                dict(
                    name=x.label,
                    start=hex(x.start),
                    exclusive_end=hex(x.end),
                    sha256=digest(self.image.at(x.start, x.end - x.start)),
                )
                for x in self.scope
            ],
            completed=dict(sorted(self.totals.items())),
            blocks=sum(self.spans.values()),
            globals={hex(a): n for a, (_, n) in self.globals.items()},
        )
