"""Cross skill-derived and equipment-derived Versatility with current Arts Iai contacts."""

import unicorn as u
from lab import check, u16
from passive_skills import configure
from paths import observe
from status_factory import permit

IAI = 0x91B3
RESOURCE = "0x600000184"


def setup(vm):
    configure(vm)
    for x in (0x230E004, 0x230DFD4, 0x3F3190, 0x262EC0):
        permit(vm, x)
    tools = vm.ar.rows(414, 68, 51)
    skills = {k for k, b in vm.rules.items() if b[0xB9] == 2}
    check(
        {u16(r, 28) for r in tools if u16(r, 28)} == skills,
        ("ninjutsu binding", len(skills), len({u16(r, 28) for r in tools})),
    )
    vm.resource(0x3E200000, 0x8C8, vm.ar[414], 68, 0x18, 2, 4099)
    for i, b in enumerate(tools):
        check(vm.run(0xA79340, rdx=u16(b, 28)) == 0x3E201008 + i * 68, ("skill", i))
    check(vm.run(0xA79340, rdx=IAI) == 0, "Iai outside tool list")
    observe(vm)

    def read(uc, ip, size, ctx):
        sp = vm.reg_get("rsp")
        vm.graph[hex(ip)] = [
            vm.xmm(10),
            vm.xmm(7),
            vm.fp(sp + 0x30),
            vm.fp(sp + 0x34),
            vm.fp(sp + 0x38),
            vm.fp(sp + 0x3C),
        ]

    for ip in (0x69E707, 0x69E858, 0x6A4101, 0x6A4214):
        vm.uc.hook_add(u.UC_HOOK_CODE, read, begin=ip, end=ip)
    vm.raw_physical = None
