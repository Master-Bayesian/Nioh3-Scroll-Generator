"""Trace the current Arts Proficiency state to the packet writer."""

import struct

import unicorn as u
from coexistence import ATAGO, assemble, build_items, projection
from curves import by_key
from iai import IAI
from iai import setup as attacks
from lab import check, p16, p32, u16, u32
from machine import ACTOR, BANK, HANDLE, PACKET, STACK, STATE, f, fl, q
from passive_skills import GLOBAL, setskill
from status_factory import mirror, permit, pointer
from versatility import make, prime, release

DB = 0x3E400000
POOL = 0x3E600000
OBJ = POOL + 0x300
CTRL = POOL + 0x600
Agent = POOL + 0x1000
STEP = POOL + 0x3000
PARAM = POOL + 0x5000
HEAD = POOL + 0x7000
ARTS = 0x36D8
SOURCE = 0x7011
SECRET = 0xFA29
TABLE = 0x3C30A70


def configure(vm):
    attacks(vm)
    for a in (
        0x9312A8,
        0x930490,
        0x9324B4,
        0x699100,
        0x699158,
        0x69A094,
        0x109B7A0,
        0x260DA8,
        0x25FBB4,
        0xA53778,
        0x1C4CB42,
        0xABB608,
        0x92F91C,
        0x4E184,
        0x92E764,
        0x93046C,
        0x9303EC,
        0x23C5D0,
        0x167B28,
        0xC8C848,
        0xCA919C,
        0xCB7CE0,
        0xCB7CF0,
        0x3D9CB4,
        0x9304F4,
        0x165F20,
    ):
        permit(vm, a)
    vm.constant(0x4EE6918, p32(0), "initialized auxiliary guard")
    vm.constant(0x4EE6910, q(0), "empty auxiliary owner")
    vm.constant(0x4A0F970, p32(0), "zero vector ready")
    vm.constant(0x4A0F8B0, p32(0), "forward vector ready")
    vm.constant(0x4A0F960, q(0), "initialized zero vector xy")
    vm.constant(0x4A0F968, q(0), "initialized zero vector zw")
    vm.constant(0x4A0F8A0, q(0), "initialized forward vector xy")
    vm.constant(0x4A0F8A8, f(1) + f(0), "initialized forward vector zw")
    vm.constant(0x4EC2958, q(0), "current positions")
    for a in (
        0x6B4D30,
        0x109AD60,
        0x92C6C8,
        0x315C90,
        0x6B4CE0,
        0xA17248,
        0x92E6F4,
        0xAC9290,
        0xAAC1CC,
        0x2289608,
        0xA76FC0,
        0xAAC200,
        0x2289670,
        0x3D4950,
        0x92E524,
        0x210C10,
        0x109AFB0,
        0x59812C,
        0x18B918,
        0x21A094,
        0xAAA0B4,
        0x6FAF20,
        0x6FC45C,
        0x219CEC,
        0x5A18C8,
        0x92E400,
        0x92F660,
        0x25CC14,
        0x5A18E4,
        0x20E748,
        0x165F40,
        0x1473CC,
    ):
        permit(vm, a)
    vm.resource(DB, 0x890, vm.ar[129], 88, 0x48, 2, 1021)
    vm.buffer(POOL, 0x20000)
    for a in (
        0xAD5ACC,
        0xAD5B44,
        0xAD5BA4,
        0x253688,
        0x21AA10,
        0x21AAE0,
        0x21A948,
        0x21A864,
        0xE9D39C,
        0x1C7DE68,
        0x1C7DE8C,
        0x1C7DE20,
        0x1C7DE44,
        0x6A50C,
        0x6FCF44,
        0x6FCF84,
        0x230127C,
        0x2305B20,
        0x230FB54,
        0x31A0B8,
        0x32F458,
        0x32F444,
        0x260DA8,
        0x319F28,
        0x6FCFC0,
        0x22FCECC,
        0x2303F5C,
        0x23058F0,
        0x2305CEC,
        0x7E4870,
        0x6FB148,
        0x6FC198,
        0x6C5D44,
        0x71B66C,
        0x22FBC40,
        0x22FBD40,
        0x22FC050,
        0x230147C,
        0x22FC5A4,
        0x22FB520,
        0x2304230,
        0x22FAD34,
        0x2300474,
        0x2305300,
        0x6FB094,
        0x6FB0BC,
        0x6FB92C,
        0x6FBB70,
        0x6FC224,
        0x6FB238,
        0x6FC1D4,
        0x6FC2B0,
        0x6FBBBC,
        0x6FBC28,
        0x6FBAF0,
        0x6FB710,
        0x6FB354,
        0x6FB4F4,
        0x6FB6B4,
        0x637C4,
        0xAC0C38,
        0x6FB888,
        0x6FA114,
        0x6FAE70,
        0x6FC2E4,
        0x6FC954,
        0x6FD174,
        0x6FAF88,
        0x7C56D4,
        0x1DC2F88,
        0x9304F4,
        0x2286DF4,
        0xAA9AA0,
        0x5AE1DC,
        0x7C58C0,
        0x7C5B6C,
        0x6FAFDC,
        0x6FC414,
        0x1CC04F8,
        0x31224C,
        0x7C57F0,
        0x21A3B0,
        0x72F324,
        0x228B8F8,
        0x10D3A74,
        0x3DB5BC,
        0x17FA3C,
        0x581140,
        0x3F1BB4,
        0x7C5B84,
        0x7C5AE4,
        0x7E53EC,
        0x203528,
        0x326F6C,
        0x204334,
        0x1B5E984,
        0x6FC484,
        0x6FC3F0,
        0x6F9FF4,
        0x6FD320,
        0x30180C,
        0x7C58A8,
        0x303BAC,
        0x7C5888,
        0x1C03390,
        0x30252C,
        0x3290CC,
        0x3291E4,
        0x32927C,
        0x6FA2A8,
        0x6FA3D8,
        0x6FAA08,
        0x6FA76C,
        0x6FA7B4,
        0x6FA330,
        0x6FA064,
        0x6FA154,
        0x6F9F8C,
        0x6F9FBC,
        0x6FA98C,
        0x6FA918,
        0x6FA8A4,
        0x6FA844,
        0x557D8,
        0x6FA9B8,
        0x6FA944,
        0x6FA8D0,
        0x21A69C,
        0xA46A50,
        0x6FBC6C,
        0x6FBCCC,
        0x6FC03C,
        0x6FBD1C,
        0x6FB9A8,
        0x6FBB18,
        0x6FBC44,
        0x1BDE496,
        0x6FD354,
        0x627F1C,
        0x6FA230,
        0x6F979C,
        0x6FA04C,
        0x6FC0B4,
        0x6FBB44,
        0x3DB5F4,
        0x21A9B0,
        0x6FD2BC,
        0x6FD3B4,
        0x6FD3CC,
        0x3F29E8,
        0x7C5700,
        0x6FA1E0,
        0x10D1DB0,
        0x10D3793,
        0x320A54,
        0x25773C,
        0xAF9604,
        0x909CFC,
        0x92E77C,
        0x92F89C,
        0x71B490,
        0xAB9C74,
        0x22836B0,
        0x93044C,
        0x6992EC,
        0x93046C,
        0x85AC28,
        0x311AD0,
        0x311B20,
        0x699540,
        0x69959C,
        0x930514,
        0x2292C50,
        0x6C714C,
        0x65260C,
        0x699BFC,
        0x698DBC,
        0x2290108,
        0x927780,
        0x18886C,
        0xA81580,
        0x5A6BAC,
        0xAB44B0,
        0x69A0AC,
        0xA90168,
        0xACBE14,
        0xA18274,
        0xADD984,
    ):
        permit(vm, a)
    vm.allow(0x6FC870, 0x6FC8DC, "ten effective parameters")
    vm.allow(0x1BD8496, 0x1BD84DE, "Arts history tree and alternative cap")
    vm.arena.aux[0xAD5BCC] = 0x40
    vm.allow(0xAD5BCC, label="allocation boundary for history sentinel")
    vm.uc.hook_add(u.UC_HOOK_CODE, vm.arena.alloc, begin=0xAD5BCC, end=0xAD5BCC)
    vm.run(0xAD5ACC, rcx=OBJ, rdx=ACTOR, r8=SOURCE)
    check(
        pointer(vm, OBJ) == TABLE
        and vm.val(OBJ + 0x1C) == SOURCE
        and pointer(vm, OBJ + 8) == ACTOR,
        "constructor",
    )
    check(
        mirror(vm, TABLE, 0x10) == 0x21A92C and mirror(vm, 0x3C14CB8, 0xC0) == 0x32F444,
        "stored virtual target",
    )
    info = vm.run(0x21AA10, rcx=OBJ)
    check(info == DB + 0x1008 + 88 * 27 and vm.run(0x21AAE0, rcx=DB, rdx=SOURCE) == info, "lookup")
    check(vm.run(0x21A92C, rcx=OBJ) == ARTS, "type")
    params = [vm.run(0x6FC844, rcx=OBJ, rdx=i) for i in range(10)]
    check(
        params == [20, 10, 0xFFFFFFFF, 0xFFFFFFFF, 70, 0xFFFFFFFF, 10, 50, 100, 0xFFFFFFFF], params
    )
    check(vm.run(0x21A948, rcx=OBJ) & 255 == 0, "active")
    vm.put(CTRL + 8, q(Agent))
    vm.put(Agent, q(0x3C14CB8))
    vm.put(Agent + 0xE34, f(1.0) * 11)
    vm.put(Agent + 0xE98, f(1.0) * 3)
    vm.put(Agent + 0xE0, q(ACTOR) + q(STEP))
    vm.put(STEP + 0x20, q(PARAM))
    vm.put(PARAM + 0xDC, p32(IAI))
    vm.allow(0x1C033C4, 0x1C03554, "active Arts release path")
    vm.constant(0x48F2608, q(0), "no user interface")
    vm.allow(0x1C5F364, 0x1C5F48D, "Arts swap")
    check(
        mirror(vm, TABLE, 0x20) == 0xAE7700 and mirror(vm, 0x3C14CB8, 0x178) == 0x31AD90, "vslots"
    )
    look = {u16(r, 0x4A) for r in vm.ar.rows(129)} - {0, 65535}
    res = []
    for i, data in enumerate(vm.ar.members):
        if len(data) > 8 and len(data) == 8 + u32(data, 4) * 32:
            for off in range(0, 32, 2):
                keys = [u16(row, off) for row in vm.ar.rows(i)]
                res.append(
                    (
                        len(look.intersection(keys)),
                        u16(vm.ar.rows(129)[27], 0x4A) in keys,
                        i,
                        off,
                        len(keys),
                        len(set(keys)),
                    )
                )
    check(sorted(res, reverse=True)[0] == (142, True, 1417, 20, 145, 145), "linked registry")
    vm.resource(0x3E800000, 0x898, vm.ar[1417], 32, 20, 2, 547)
    check(vm.run(0x6FC198, rcx=SOURCE) == 0x3E801008 + 32 * vm.slot_rows[0x4734], "scope")
    vm.put(ACTOR + 0x3440, q(ACTOR))
    actors = pointer(vm, pointer(vm, 0x48F1640))
    if actors and pointer(vm, actors + 0x48) == 0:
        vm.put(actors + 0x48, q(POOL + 0x17000))
    vm.allow(0x17FA68, 0x17FACC, "statistics key 2B82")
    vm.allow(0x3DD767, 0x3DD7D3, "contact action activation condition")
    vm.put(actors + 0xB8, q(POOL + 0x19000))
    vm.constant(0x4EBA0F8, q(POOL + 0x18000), "discard statistics A0")
    vm.stats_calls = 0

    def statistics(uc, addr, size, ctx):
        sp = vm.reg_get("rsp")
        ret = pointer(vm, sp)
        expected = {0x7C59EE: 0xA0, **getattr(vm, "stat_edges", {})}
        check(
            ret in expected and (vm.reg_get("edx"), vm.reg_get("r8d")) == (expected[ret], 1),
            ("statistics edge", hex(ret)),
        )
        vm.stats_calls += 1
        vm.reg_set("rax", 0)
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", ret)

    vm.uc.hook_add(u.UC_HOOK_CODE, statistics, begin=0x581140, end=0x581140)
    vm.arena.aux[0x627E9C] = 0x20
    vm.allow(0x627E9C, label="linked list node allocator")
    vm.uc.hook_add(u.UC_HOOK_CODE, vm.arena.alloc, begin=0x627E9C, end=0x627E9C)
    for slot in (0, 0x30, 0x38, 0x50, 0x70):
        mirror(vm, TABLE, slot)
    alloc = 0x41000000
    vm.buffer(alloc, 0x400000)
    vm.arts_allocator = alloc
    vm.put(alloc + 0x3F96C0, q(alloc + 0x200))
    vm.put(alloc + 0x200, q(alloc + 0x400))
    vm.put(alloc + 0x428, q(alloc + 0x800))
    vm.created = 0

    def object_request(uc, addr, size, ctx):
        check(
            vm.reg_get("r9") == alloc + 0x800
            and vm.reg_get("edx") == 0xC8
            and vm.reg_get("rcx") == alloc + 0x200,
            "object space",
        )
        vm.created += 1
        vm.put(OBJ, bytes(0xC8))
        vm.reg_set("rax", OBJ)
        vm.reg_set("rip", 0x6FAD4C)

    vm.uc.hook_add(u.UC_HOOK_CODE, object_request, begin=0x6FAD49, end=0x6FAD49)
    vm.put(Agent + 0x10, q(POOL + 0x17400))
    vm.put(POOL + 0x17400, q(POOL + 0x17500))
    vm.effects_calls = 0

    def effects(uc, addr, size, ctx):
        check(
            vm.reg_get("rcx") == POOL + 0x17400 and vm.reg_get("edx") == 0xFFFFFFFF,
            "agent effect event",
        )
        vm.effects_calls += 1
        vm.reg_set("rip", 0x6FD3F9)

    vm.uc.hook_add(u.UC_HOOK_CODE, effects, begin=0x6FD3F3, end=0x6FD3F3)
    permit(vm, 0x6F97B4)

    def deferred(uc, addr, size, ctx):
        check(vm.reg_get("rcx") == POOL + 0x17400, "visual slot 170")
        vm.effects_calls += 1
        vm.reg_set("rip", 0x6F97E1)

    vm.uc.hook_add(u.UC_HOOK_CODE, deferred, begin=0x6F97DB, end=0x6F97DB)
    vm.disposed = []

    def destroy(uc, addr, size, ctx):
        check(
            vm.reg_get("rcx") == OBJ
            and vm.reg_get("rdx") == 0
            and not vm.peek(OBJ + 0x14, 1)[0] & 0x20,
            "destruction precondition",
        )
        vm.disposed.append(OBJ)
        vm.reg_set("rip", 0x6FB471)

    vm.uc.hook_add(u.UC_HOOK_CODE, destroy, begin=0x6FB453, end=0x6FB453)
    for a in (0xA6E7E8, 0x262B1C, 0x72E7B0, 0x72E760, 0xA9EFE4, 0x72F474):
        permit(vm, a)
    vm.arts_world = actors
    vm.arts_definition = info
    vm.arts_parameters = params
    vm.arts_curve = by_key(vm.ar, False)[0xEACD]


def active(vm, on=True, section=0):
    for index, off in enumerate((0x3468, 0x3448)):
        sentinel = POOL + 0x8000 + 0x100 * index
        node = sentinel + 0x40
        use = index == section and on
        vm.put(ACTOR + off, q(sentinel) + q(int(use)))
        vm.put(sentinel, q(node if use else sentinel) * 2)
        vm.put(node, q(sentinel) * 2 + q(OBJ))
    vm.put(ACTOR + 0x34A8, b"\0")
    vm.put(ACTOR + 0x3B0, q(CTRL))
    check(
        vm.run(0x260BC0, rcx=ACTOR, rdx=ARTS)
        == vm.run(0x6FC71C, rcx=ACTOR, rdx=ARTS)
        == (OBJ if on else 0),
        "paired lookup",
    )


def history(vm):
    head = pointer(vm, OBJ + 0x98)

    def walk(x):
        if x == head:
            return []
        return (
            walk(pointer(vm, x))
            + [
                (
                    u16(vm.peek(x + 0x1C, 2), 0),
                    struct.unpack("<i", vm.peek(x + 0x20, 4))[0],
                    vm.fp(x + 0x24),
                )
            ]
            + walk(pointer(vm, x + 0x10))
        )

    result = walk(pointer(vm, head + 8))
    check(result == sorted(result) and len(result) == vm.val(OBJ + 0xA0), "tree")
    return result


def transition(vm, before, after=(IAI, 1), dispatch=False):
    vm.put(OBJ + 0xA8, struct.pack("<H2xi", *before))
    vm.put(PARAM + 0xDC, p32(after[0]))
    vm.put(Agent + 0xA68, struct.pack("<i", after[1]))
    check(
        vm.run(0x6C5D44, rcx=CTRL) & 65535 == after[0]
        and vm.run(0x71B66C, rcx=CTRL) == (after[1] & 0xFFFFFFFF),
        "incoming",
    )
    vm.run(0x6FB094 if dispatch else 0xAE7700, rcx=ACTOR if dispatch else OBJ, rdx=11)
    return history(vm)


def learned(vm, secret=0):
    setskill(vm, SECRET if secret >= 0 else None)
    vm.put(GLOBAL + 0x218, bytes([max(0, secret)]))
    check(vm.run(0x31A0B8, rcx=HANDLE, rdx=SECRET) & 255 == max(0, secret), "learned word")


OLD = STEP + 0x400
PRIOR = PARAM + 0x400
SEQ = ACTOR + 0x3908
FLASH = 0x44AC


def natural(vm, new, old=None, kind=0, owner=ACTOR):
    seq = owner + 0x3908
    vm.put(seq + 0x28, q(ACTOR))
    vm.put(STEP, p32(u16(new, 12)))
    vm.put(STEP + 0x20, q(PARAM))
    vm.put(PARAM, new)
    vm.put(Agent + 0xA68, struct.pack("<i", kind))
    if old is not None:
        vm.put(OLD, p32(u16(old, 12)))
        vm.put(OLD + 0x20, q(PRIOR))
        vm.put(PRIOR, old)
    vm.put(Agent + 0x118, q(OLD if old is not None else 0))
    vm.run(0x6FC954, rcx=seq, rdx=STEP, r8=OLD if old is not None else 0, r9=POOL + 0xE000)
    return [
        hex(vm.val(seq + 0x4C) & 65535),
        vm.peek(seq + 0x56, 1)[0],
        vm.val(OBJ + 0x92) & 65535,
        hex(vm.val(OBJ + 0xA8) & 65535),
        0xAE7700 in vm.history,
        history(vm) if pointer(vm, OBJ + 0x98) else [],
    ]


def arm(vm):
    from iai import RESOURCE
    from motion_index import split_action, split_binding

    vm.sk = split_action(split_binding()[2][RESOURCE][2])[0]
    a = vm.arts_world
    vm.put(a + 0x16A8, q(POOL + 0x1A000) + q(POOL + 0x1A004))
    vm.put(POOL + 0x1A000, p32(99))
    vm.put(POOL + 0x17000, q(POOL + 0x1B000) + q(1))
    vm.put(POOL + 0x1B000, q(99) + q(POOL + 0x1C000))
    vm.put(POOL + 0x1C000, q(ACTOR))
    cache = POOL + 0x1F000
    vm.put(POOL + 0x170A0, q(cache) + q(1))
    vm.put(cache, q(vm.val(ACTOR + 4)) + q(cache + 0x100))
    vm.put(cache + 0x108, q(cache + 0x200) + q(0))
    vm.put(cache + 0x200, q(cache + 0x200) * 2)
    permit(vm, 0xA6F698)
    vm.arena.aux[0x72F1C0] = 0x20
    vm.allow(0x72F1C0, label="status registry list node allocator")
    vm.uc.hook_add(u.UC_HOOK_CODE, vm.arena.alloc, begin=0x72F1C0, end=0x72F1C0)
    for a in (
        0xAB3C48,
        0x6FD3B0,
        0x6FD184,
        0x6B1758,
        0xA179BC,
        0x493300,
        0x3115AC,
        0x311318,
        0x31135C,
        0x21A730,
        0x30264C,
        0xADF53C,
        0x18BC18,
    ):
        permit(vm, a)
    for a in (0xA1ACB0, 0xA1AD6C):
        permit(vm, a)
    check(
        mirror(vm, TABLE, 0x40) == 0xAB3C48 and mirror(vm, TABLE, 0x68) == 0x6FD3B0,
        "update targets",
    )

    def retire(uc, addr, size, ctx):
        ptr = vm.reg_get("rdx")
        site, cont = {0xA6E811: (0x627E9C, 0xA6E816), 0x72E789: (0x72F1C0, 0x72E78E)}[addr]
        check(any(t[0] == ptr and t[2] == site for t in vm.arena.objects), "allocated list node")
        vm.reg_set("rip", cont)

    vm.uc.hook_add(u.UC_HOOK_CODE, retire, begin=0x72E789, end=0x72E789)
    vm.uc.hook_add(u.UC_HOOK_CODE, retire, begin=0xA6E811, end=0xA6E811)
    vm.initial_cursor = vm.arena.start


def set_tree(vm, secret, passive=False):
    from passive_skills import VERS

    learned(vm, secret)
    if passive:
        node = GLOBAL + 0x300
        head = GLOBAL + 0x100
        old = GLOBAL + 0x200
        vm.put(node, q(head) + q(old) + p16(VERS) + bytes(6) + p16(1) * 3)
        vm.put(old, q(node))
        vm.put(GLOBAL + 0x1000, q(old) + q(node))
    for k, flag in ((SECRET, secret), (VERS, int(passive))):
        check(vm.run(0x31A0B8, rcx=HANDLE, rdx=k) & 255 == flag, ("registered", k, flag))


def begin(vm, passive=True, secret=1, meter=100.0, maximum=100.0):
    prime(vm, rebuilt=True)
    check(vm.arena.start >= vm.initial_cursor, "arena moved backwards")
    cache = POOL + 0x1F000
    vm.put(cache + 0x108, q(cache + 0x200) + q(0))
    vm.put(cache + 0x200, q(cache + 0x200) * 2)
    vm.put(OBJ, bytes(0xC8))
    vm.put(SEQ, bytes(0x90))
    vm.put(Agent + 0x118, q(0))
    vm.put(ACTOR + 0xAB94, p32(0))
    vm.put(ACTOR + 0x37A8, p32(0))
    vm.put(ACTOR + 0x2DF4, f(0))
    active(vm, False)
    set_tree(vm, secret, passive)
    vm.run(0xA1ACB0, rcx=SEQ)
    vm.times = [vm.fp(SEQ + s) for s in range(0x58, 0x90, 4)]
    check(
        vm.times
        == [
            400.0,
            500.0,
            100.0,
            200.0,
            300.0,
            10.0,
            1000.0,
            500.0,
            1800.0,
            1200.0,
            50.0,
            80.0,
            70.0,
            60.0,
        ],
        "current Arts parameters",
    )
    vm.put(SEQ + 8, q(ACTOR) + f(meter) + f(maximum) + q(ACTOR))
    vm.put(SEQ + 0x28, q(ACTOR))
    vm.prior = None
    vm.previous_param = None
    vm.secret = secret
    vm.passive = passive
    vm.before_objects = vm.created
    vm.finished = len(vm.disposed)
    vm.external_status = {}


def build_case(vm, drop=(), passive=True, armor=ATAGO):
    vm.put(ACTOR + 0x3B0, q(0))
    vm.put(ACTOR + 0xAB94, p32(0xFFFFFFFF))
    vm.put(ACTOR + 0x2DF4, f(0))
    vm.put(ACTOR + 0x37A8, p32(0))
    active(vm, False)
    vm.put(ACTOR + 0x3B0, q(0))
    setskill(vm, None)
    data = projection(vm, armor, "equipment", direct=True)
    from lab import WORK, digest
    from wear import identify

    items = assemble(data, drop=drop)
    actual = identify(items)
    if not drop:
        path = WORK / ("eleven-atago.bin" if armor else "eleven-eccentric.bin")
        check(actual == path.read_bytes(), "direct equipment")
    vm.projection = digest(actual)
    result = build_items(vm, items, 1, passive)
    check(vm.fp(BANK + 0xB48) == (0.0 if 15 in drop else fl(0.2)), ("core", result))
    return result


def is_active(vm):
    first = vm.run(0x6FC71C, rcx=ACTOR, rdx=ARTS)
    check(first in (0, OBJ) and first == vm.run(0x260BC0, rcx=ACTOR, rdx=ARTS), "lookup agreement")
    return first == OBJ


def ask(vm, number):
    return vm.run(0x25FBB4, rcx=CTRL, rdx=number) & 255


def commit(vm, p, h, kind=None, owner=ACTOR):
    if kind is None:
        kind = u32(vm.items[0x4BF7], 0x58)
    move = natural(vm, p, vm.prior, kind, owner)
    vm.prior = p
    return activate(vm, h, move, owner)


def activate(vm, h, move, owner=ACTOR):
    seq = owner + 0x3908
    allowed = ask(vm, 0x101)
    meter = vm.fp(seq + 0x10)
    prior = vm.created
    vm.put(POOL + 0x1D000, h)
    original = vm.peek(ACTOR + 0x590, 0x1EE8)
    save = vm.peek(owner + 0xA00 + 0x9F60, 16)
    alloc_ptr = vm.peek(0x4E3C630, 8)
    vm.put(0x4E3C630, q(vm.arts_allocator))
    pri = vm.peek(owner + 0xA00, 8)
    vm.put(owner + 0xA00, q(ACTOR))
    vm.put(POOL + 0x1D800, bytes(128))
    vm.put(owner + 0xA00 + 0x9F60, q(POOL + 0x1D800) + p32(0) + p32(1))
    vm.run(0x3DD767, 0x3DD7D3, rsi=Agent, rdi=POOL + 0x1D000, xmm13=0.01, xmm10=0.0)
    vm.put(0x4E3C630, alloc_ptr)
    vm.put(owner + 0xA00, pri)
    vm.put(owner + 0xA00 + 0x9F60, save)
    check(original == vm.peek(ACTOR + 0x590, 0x1EE8), "equipment changed")
    activated = 0x7C58C0 in vm.history
    asked = 0x6FAF88 in vm.history
    reached = 0x6FAE70 in vm.history
    on = is_active(vm)
    return dict(
        transition=move[:5],
        eligible=allowed,
        activation_path=activated,
        constructed=vm.created - prior,
        requested=asked,
        retired=reached,
        meter=[meter, vm.fp(seq + 0x10)],
        timer=vm.fp(seq + 0x40),
        active=on,
        queries=[ask(vm, k) for k in (0xEE, 0x104, 0x12A)],
        keys=history(vm) if on else [],
    )


def tick(vm, delta, action=None):
    if action is not None:
        vm.put(PARAM, vm.sk[action][0])
    eligible = ask(vm, 0x101)
    old = vm.fp(SEQ + 0x40)
    vm.run(0x219CEC, 0x219DAA, rcx=ACTOR + 0x3440, xmm1=delta, stack=STACK - 8, stop_sp_delta=-0x88)
    check(0x6FB9A8 in vm.history and 0x21A9B0 in vm.history, "two lists")
    retained = int(0x25399C not in vm.history)
    vm.run(0x18B918, rcx=SEQ, xmm1=delta)
    elapsed = 0x18BA43 in vm.history
    refresh = 0x7C5700 in vm.history
    asked = 0x6FAF88 in vm.history
    return [
        eligible,
        delta,
        old,
        vm.fp(SEQ + 0x40),
        elapsed,
        refresh,
        asked,
        retained,
        is_active(vm),
        vm.peek(OBJ + 0x50, 1)[0],
    ]


def fire(vm, h, dispatch=True, owner=ACTOR, settle=None):
    from contact_chain import MAIN, OFFSETS
    from versatility import EVENT, current, entry

    state = current(vm, owner)
    inputs = make(vm, h)
    vm.raw_physical = None
    vm.raw_elemental = None
    vm.graph = {}
    vm.put(owner + 0x37A8, p32(0))
    vm.put(owner + 0x2DF4, f(0))
    from packet_filters import DESC, TARGET

    vm.put(ACTOR + 0x110, f(0.0) + f(0.0) + f(10.0) + f(0.0))
    vm.put(TARGET + 0x110, bytes(16))
    vm.put(TARGET + 0x120, b"".join(f(i % 5 == 0) for i in range(16)))
    vm.put(DESC + 0x324, p16(90) + p16(0))
    vm.run(0x9312A8, rcx=PACKET, limit=500000)
    check(
        MAIN in vm.history and 0x931E6A in vm.history,
        ("parent hit", [hex(a) for a in vm.history if 0x931E30 <= a < 0x931E90]),
    )
    response = dict(
        input=inputs[2],
        value=[vm.fp(PACKET + k) for k in OFFSETS],
        keys=[hex(u16(vm.peek(PACKET + k, 2))) for k in (0x136, 0x138, 0x294)],
        kind=hex(vm.val(PACKET + 0x148)),
        tags=list(vm.peek(PACKET + 0x29A, 3)),
        art=vm.fp(PACKET + 0x178),
        raw=[vm.raw_physical, vm.raw_elemental],
        pools=vm.graph.get("0x6a4101"),
        queried=0x230DD9C in vm.history,
        before=state,
    )
    if settle is not None:
        settle(vm, response)
    if dispatch:
        vm.run(
            0x938ECE,
            0x939003 if vm.passive else 0x939242,
            limit=300000,
            rcx=STATE,
            rax=STATE,
            rsi=ACTOR,
            r13=PACKET,
            r15=0,
            rbp=STACK + 0x200,
            xmm12=0.0,
        )
        check((EVENT in vm.history) == vm.passive, "actual packet dispatch")
        if vm.passive:
            first, second = [int(t, 16) for t in response["keys"][:2]]
            tok = vm.peek(STACK + 0x258, 16)
            check(
                tok == entry(first or second, int(response["kind"], 16), 2),
                ("history token", tok.hex()),
            )
            response.update(token=tok.hex())
    response.update(after=current(vm, owner))
    release(vm)
    return response


def step(vm, j, ix=0, kind=None, dispatch=True):
    p, h, _, _, g, _, action = vm.sk[j]
    process = commit(vm, p, h[ix], kind)
    packet = fire(vm, h[ix], dispatch)
    return dict(
        index=j, action=action, hit=g[0][ix], skill=hex(u16(p, 0xDC)), **process, packet=packet
    )


def lifecycle(vm, flag):
    vm.put(OBJ + 0x50, bytes([flag]))
    vm.put(POOL + 0xB000, p32(0xFFFFFFFF) + p32(SOURCE) + p32(0) + p32(0xFFFFFFFF) + bytes(16))
    match = vm.run(0x6FB888, rcx=ACTOR + 0x3440, rdx=OBJ, r8=POOL + 0xB000, r9=0) & 255
    vm.run(0x6FAFDC, rcx=ACTOR, rdx=SOURCE, r8=0)
    touched = 0x6FAE70 in vm.history
    return [
        flag,
        match,
        touched,
        is_active(vm),
        len(vm.disposed) - vm.finished,
        vm.val(ACTOR + 0x3470),
    ]
