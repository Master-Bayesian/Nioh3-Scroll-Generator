"""Current guardian prototype and its temporary secondary stat model."""

from lab import check, i32, u32
from machine import STACK, q
from status_factory import mirror, permit, pointer

DESC = 0x4B200000
LEAVES = (
    0x5383AC,
    0xC41510,
    0xA43EF4,
    0x6F8B4C,
    0x2547B8,
    0x6F8BF4,
    0x25488C,
    0xA40794,
    0x256648,
    0x2544C4,
    0x9D0F70,
    0x253A58,
    0xA7A864,
    0xA744B0,
    0x9A8FC8,
    0x9A901C,
    0x9A9070,
    0xA70354,
    0xA1ACB0,
    0x9BFEC8,
    0x257E64,
    0x2549B8,
    0x2557B8,
    0x128480,
    0x255544,
    0x25573C,
    0x254C38,
    0x2562FC,
    0x255C74,
    0x255BE8,
    0x255B84,
    0x257F50,
    0x257EF4,
    0x257EDC,
    0x257FAC,
    0x258010,
    0x2580D8,
    0x25893C,
    0x258184,
    0x2582A8,
    0x257820,
    0x257A88,
    0x2583E4,
    0x258530,
    0x3206C0,
    0x79679C,
    0x258BC4,
    0x6F92D0,
    0x6F9270,
    0x6B4838,
    0x6F92F8,
    0x6172AC,
    0x6F8B94,
    0x148A20,
    0x254780,
    0x254934,
    0x1C7E6D8,
    0x254860,
    0x31569C,
    0x253E74,
    0x2540F0,
    0x254634,
    0x2541C4,
    0x254284,
    0x254344,
    0x254404,
    0x2545AC,
    0x2546B4,
    0x627EFC,
    0x9D12A8,
    0x9D11E8,
    0x9D1128,
    0x9D1068,
    0x9D0FE8,
    0x2564AC,
    0x253A98,
    0x2539D8,
    0x254C78,
    0x313964,
    0x9A90EC,
    0x9A90C4,
    0x9A91A8,
    0x9A9264,
    0x257058,
    0xA1AD6C,
    0x9BFEFC,
    0x6F77F8,
    0x6F9444,
    0x6F9350,
)
TABLES = (
    0x3C21848,
    0x3C0F220,
    0x3BFC5C8,
    0x3C0F230,
    0x3BFC5D8,
    0x3D95FD0,
    0x3BFC598,
    0x3C1E3D8,
    0x3C1E438,
    0x3C1E498,
    0x3BFC5A8,
    0x3BFC5B8,
    0x3C1E6D0,
    0x3C24248,
    0x3C23EC8,
    0x3C24D80,
)


HEAP = 0x4B600000


class SpiritArena:
    """Storage for temporary native objects. No combat operation is replaced."""

    def __init__(self, vm):
        from attributes import ALLOC, CONTROL, DROP, MEMORY, VIRT

        self.vm = vm
        self.alloc = ALLOC
        self.free = DROP
        self.control = CONTROL
        self.active = {}
        self.retired = 0
        self.cursor = HEAP
        self.requests = set()
        vm.buffer(HEAP, 0x200000)
        for offset in (0x3F9728, 0x3F96C0):
            vm.put(MEMORY + offset, q(CONTROL))
        vm.put(VIRT + 0x28, q(ALLOC))
        vm.put(VIRT + 0x30, q(ALLOC))

    def release(self, where):
        check(where in self.active, ("unexpected release", hex(where)))
        extent = self.active.pop(where)
        check(
            self.vm.peek(where - 16, 16) == b"\xa5" * 16
            and self.vm.peek(where + extent, 16) == b"\x5a" * 16,
            "overrun",
        )
        self.retired += 1

    def dispose(self, addr, p):
        vm = self.vm
        sp = vm.reg_get("rsp")
        check(STACK - 0xE000 < sp < STACK - 0x3000, "guardian cleanup depth")
        ret = pointer(vm, sp)
        tail = (
            addr == 0xA85B88
            and ret == 0x254B96
            and vm.history[-2] == 0x255D1D
            and vm.image.at(0x255D25, 1) == b"\xe9"
            and 0x255D2A + i32(vm.image.at(0x255D26, 4)) == addr
        )
        direct = vm.image.at(ret - 5, 1) == b"\xe8" and ret + i32(vm.image.at(ret - 4, 4)) == addr
        check(
            addr in (0xA85B88, 0xA882FC, 0xA882DC, 0xA82A70) and (tail or direct),
            ("unexpected release site", hex(addr), hex(ret)),
        )
        self.release(p)
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", ret)
        return True

    def service(self, addr):
        vm = self.vm
        sp = vm.reg_get("rsp")
        if not STACK - 0xE000 < sp < STACK - 0x3000:
            return False
        ret = pointer(vm, sp)
        direct = vm.reg_get("rcx") != self.control
        if direct:
            check(
                vm.image.at(ret - 5, 1) == b"\xe8" and ret + i32(vm.image.at(ret - 4, 4)) == addr,
                "direct allocation",
            )
            size = vm.reg_get("ecx") if addr == self.alloc else vm.arena.aux.get(addr, 0)
            check(size > 0, ("unexpected deep call", hex(ret), hex(addr)))
        else:
            size = vm.reg_get("rdx")
            check(addr in (self.alloc, self.free), "memory callback")
        check(vm.image.lo <= ret < vm.image.hi, "caller")
        if not direct and addr == self.free:
            check(
                size in self.active, ("unexpected release", hex(ret), hex(size), len(self.active))
            )
            self.release(size)
        else:
            check(
                0 < size <= 0x10000 and self.cursor + size + 48 < HEAP + 0x200000,
                ("heap request", hex(ret), size),
            )
            self.requests.add((ret, size))
            where = self.cursor + 16
            self.cursor += (size + 47) & ~15
            vm.put(where - 16, b"\xa5" * 16 + bytes(size) + b"\x5a" * 16)
            self.active[where] = size
            vm.reg_set("rax", where)
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", ret)
        return True


EXTRA = (
    0x2557E4,
    0x25597C,
    0x255AB0,
    0x1C6FEE4,
    0x255AD4,
    0x255828,
    0x2556A8,
    0x2556D4,
    0x627910,
    0x255638,
    0x255710,
    0x255764,
    0xA8971C,
    0x254C58,
    0xA71300,
    0xA71328,
    0xA897DC,
    0x25625C,
    0x256180,
    0x2560B0,
    0xA71298,
    0xA8E8F0,
    0xA6F278,
    0xA6F29C,
    0xA712B8,
    0xA712E0,
    0xA896FC,
    0x257A74,
    0x320A2C,
    0x189FC0,
    0x320754,
    0xC504FC,
    0xC9CCB4,
    0x5391D4,
    0x6B2FCC,
    0x64EB00,
    0x6F9088,
    0x18A254,
    0xAF43C4,
    0xAF8D6C,
    0xB076E0,
    0x25761C,
    0x25773C,
    0x2571D0,
    0x3469AC,
    0x1B401B0,
    0x210C10,
    0x1EBCE8,
    0x256F20,
    0xA757F0,
    0x70DC30,
    0x69A0D4,
    0x9A8B40,
    0x211024,
    0xA90A00,
    0xA90B80,
    0xA90AC0,
    0xA90A60,
    0xA90B20,
    0xA909A0,
    0x18868C,
    0xABDE74,
    0x794F84,
    0x1C6FFAC,
    0x358138,
    0xA5E5B4,
    0xA6476C,
    0xA70594,
    0xAA421C,
    0xAF9EE0,
    0x3206F0,
    0xC414F0,
    0x1C75ECC,
    0x3489A8,
    0x3489D0,
    0x6F95D8,
    0x253BC0,
    0x1AC3204,
    0x18BF20,
    0x255958,
    0x175150,
    0x256FE8,
    0xA6F4C0,
    0x9A8EC0,
    0x256ECC,
    0x9A8F00,
    0x9A8F40,
    0x255A50,
    0x548E60,
    0x315EDC,
    0x253AE0,
    0x253DEC,
    0x253E54,
    0x9D12F0,
    0x9D1270,
    0x9D11B0,
    0x9D10F0,
    0x9D1030,
    0x25467C,
    0x25424C,
    0x25430C,
    0x2543CC,
    0x25448C,
    0x254178,
    0x255D8C,
    0x255EC4,
    0x348948,
    0x254A08,
    0x1748F0,
    0x18B880,
    0x1C6FEA0,
    0x253B78,
    0x253C58,
    0x18A138,
    0x9A8CC8,
    0x25399C,
    0x91FD98,
    0xA897FC,
    0x256478,
    0xA8975C,
    0x256408,
    0xA8973C,
    0x256398,
    0xA82E78,
    0x2565B0,
    0x627E7C,
    0x1877D8,
    0x255D34,
    0x6F95F8,
    0x6F9504,
    0x255E54,
    0x6F9544,
    0x256220,
    0x256150,
    0x256078,
    0x2560E8,
    0xA897BC,
    0x2561B8,
    0xA8979C,
    0x256294,
    0xA8977C,
    0x255EFC,
    0xA86270,
    0x255DC4,
    0xA85B88,
    0xB06FCC,
    0xD0DE38,
    0x25474C,
    0xA70314,
    0xA6BCA0,
    0xA19FC0,
    0x9B0970,
    0xA10B80,
    0xA39C54,
    0x9EFD70,
    0xA8E350,
    0x3488EC,
    0x2549EC,
    0xA896F4,
    0x565E8,
    0x6F948C,
    0x5844EC,
    0x6FD92C,
    0x2552C4,
    0x6278D8,
    0x255218,
    0x2551D0,
    0x253C24,
    0x18A100,
    0x346314,
    0x9C0080,
    0x9BFF80,
    0x58576C,
    0x253E30,
    0x2564F4,
    0x91FCA4,
    0x25644C,
    0x2563DC,
    0x25636C,
    0x256588,
    0x256004,
    0x255F80,
    0x255FAC,
    0x255FD8,
    0x255E28,
    0x255D08,
    0x255C1C,
    0x253B1C,
    0x2539F8,
    0x9BFF24,
    0xA4D854,
    0xA52B80,
    0xA658EC,
    0x6172D4,
    0x617264,
    0x255A30,
    0x198AD4,
    0x627ED4,
    0x7E4870,
    0x6FD894,
    0x3462B4,
    0x6F93F8,
    0x6F9464,
    0x255064,
    0x2553D8,
    0x255478,
    0x2552F0,
    0x254F20,
    0x2555E0,
    0x6F95AC,
    0x25655C,
    0x557D8,
    0xA4D830,
    0xA52B58,
    0x6F9584,
    0x6F8F5C,
    0x313BE4,
    0x313B00,
    0x313AA0,
    0x313A40,
    0x257038,
    0x257108,
    0xE9D3BC,
    0x54CAC,
    0x9C00C8,
    0x9C00A0,
    0x9C0028,
    0x1A2234,
    0x6F9118,
    0x257118,
    0x257158,
    0x3D4950,
    0x30A804,
    0x25887C,
    0x2577C0,
    0x189E70,
    0x320A54,
    0x327F88,
    0x1B40108,
    0x1B4024A,
    0x1EBFE0,
    0x548E2C,
    0x346554,
    0x3181F8,
    0x346530,
    0x9C330C,
    0x253AC0,
    0x253D40,
    0x253A20,
    0x627EFC,
    0x9D12C8,
    0x9D1248,
    0x9D1188,
    0x9D10C8,
    0x9D1008,
    0x254654,
    0x254224,
    0x2542E4,
    0x2543A4,
    0x254464,
    0x254150,
    0x254718,
    0x187814,
    0x2545FC,
    0x1C6FE48,
    0x3033E4,
    0xD11360,
    0x99D68C,
    0x1CB4F08,
)


def enable(vm):
    from enemy_builder import configure

    configure(vm, True)
    from contact_chain import WORLD

    vm.constant(0x4A41B90, q(0), "no party modifiers")
    vm.constant(0x48F1640, q(WORLD), "local session")
    vm.put(WORLD, q(WORLD + 0x100))
    vm.put(WORLD + 0x110, q(WORLD + 0x3000))
    vm.put(WORLD + 0x3000, q(WORLD + 0x3000))
    vm.spirit_heap = SpiritArena(vm)
    vm.allow(0x128480, 0x128505, "array release loop including split prologue")
    for addr in LEAVES + EXTRA:
        if vm.image.fnat(addr) is None:
            if addr == 0x99D68C:
                check(vm.image.at(0x99E445, 1) == b"\xc3", "extended initializer")
                vm.allow(addr, 0x99E446, "zero component")
                continue
            end = None
            for ins in vm.image.dis(addr, addr + 0x600):
                if ins.mnemonic == "int3":
                    break
                if ins.mnemonic in ("ret", "jmp"):
                    end = ins.address + ins.size
            check(end is not None, ("guardian leaf", hex(addr)))
            vm.allow(addr, end, "bounded guardian leaf " + hex(addr))
        else:
            permit(vm, addr)
    for table in (0x3C1E3D8, 0x3C1E438, 0x3C1E498):
        mirror(vm, table, 0)
    mirror(vm, 0x3C1E3D8, 0x50)
    mirror(vm, 0x3C1E3D8, 0x58)
    mirror(vm, 0x3C1E438, 0x50)
    mirror(vm, 0x3C1E438, 0x58)
    mirror(vm, 0x3C1E498, 0x50)
    for table in TABLES:
        mirror(vm, table, 8)
    vm.resource(DESC, 0x38, vm.ar[1155], 0x39C, 0x64, 4, 3079)
    check(vm.run(0x21D3FC) == DESC, "guardian prototype table")
    print(
        "styles", [(k, u32(b, 0xFC) & 3) for k, b in vm.guard.items() if u32(b, 0x6C)], flush=True
    )
    empty = DESC + 0x1F0000
    vm.run(0x99D68C, rcx=empty)
    check(vm.val(empty + 0x64C) == 0xFFFFFFFF, "empty Ki grade")
    for i, n in (
        (0x64C, 4),
        (0x71D, 1),
        (0x100, 4),
        (0x5E4, 4),
        (0x8E0, 4),
        (0x868, 4),
        (0x71B, 1),
    ):
        vm.constant(0x4F19DF0 + i, vm.peek(empty + i, n), "empty stat bank " + hex(i))
    for key in (3, 45, 465):
        proto = u32(vm.guard[key], 0x38)
        got = vm.run(0x21D488, rcx=DESC, rdx=proto)
        check(got and vm.val(got + 0x64) == proto and vm.val(got + 0x80) == 2, "spirit descriptor")
        print("guardian", key, hex(proto), hex(vm.val(got + 0x68)), flush=True)
