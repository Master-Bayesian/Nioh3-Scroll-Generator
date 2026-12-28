"""Isolate the Spirit Force Ignition scheduler and the original contact multipliers."""

from coating_contact import imbue, start
from lab import check, f32, i32, p32, u32, write
from machine import ACTOR, BANK, PACKET, f, fl, q, same
from resources import option_rows
from scene_contact import VITAL, arm, init, lookup, strike
from status_factory import permit, pointer

GAUGE = VITAL + 0x1D8
BALANCE = GAUGE + 0x1D0
WATER = "ninja-dual-swords-water-sword-water-held"
REN = "ninja-talons-ranretsu-ren-held"


def enable(vm, *, commands=True):
    import unicorn as u

    if commands:
        start(vm)
    for k in (
        0x19A780,
        0x6172AC,
        0x599640,
        0x4E9B84,
        0x71AF78,
        0x18C28C,
        0xAFEDA8,
        0x18C238,
        0xAFEDC0,
    ):
        permit(vm, k)
    for k in (
        0x18BD44,
        0x598090,
        0xAFF54C,
        0x18C168,
        0x581BF8,
        0x581C74,
        0x581C20,
        0x581BAC,
        0xE9D49C,
        0x261FC8,
        0x255A50,
        0x18C0BC,
        0xADF5EC,
        0x18BF6C,
        0x18BF20,
        0x18BF3C,
        0x599800,
        0x9A8B40,
        0x174100,
        0x5995D0,
        0x5995F4,
        0x18C294,
        0x599BD4,
        0x699B34,
        0x699BC4,
        0x18C044,
        0x92EAC8,
        0xAC1C3C,
        0x1CBCD44,
        0x93046C,
        0x6FD6F8,
        0x930490,
        0x109AD60,
        0x92E764,
        0x355FE4,
        0xAF9604,
        0x228D634,
        0xAACF28,
        0xA17248,
        0x18886C,
        0x210C10,
        0x6A50C,
        0x356180,
        0x1F38DC,
        0x30A804,
        0x1EBFE0,
        0x598074,
        0x23136A4,
    ):
        permit(vm, k)
    vm.allow(0x1B2B506, 0x1B2B5A0, "SF pending and waiting")
    vm.allow(0x93B6C2, 0x93B712, "postsettlement source and actor gauge")
    from cores import RULES
    from machine import MANAGER

    check(
        pointer(vm, 0x4EB9D50) == RULES and pointer(vm, RULES + 8) == RULES + 0x1000,
        "rules fixture",
    )
    check(not pointer(vm, MANAGER + 0x18), "separate settings")
    vm.resource(
        0x4F800000, 0x18, bytes(4) + p32(2) + p32(1) + bytes(36) + p32(15) + bytes(36), 40, 0, 4, 7
    )
    check(vm.run(0x261FC8, rcx=0x4F800000, rdx=15) == 1, "settings index")
    vm.rule = RULES + 0x1000 + 0x2F0 + 0x400 + 1
    vm.put(vm.rule, b"\1")
    check(vm.run(0x261EB0, rcx=RULES, rdx=15, r8=0) & 255, "recovery gate on")
    vm.cfg = {u32(b, 20): fl(i32(b, 16) * f32(b, 24)) for b in option_rows(vm.ar)}

    def point(uc, ip, n, data):
        vm.ign.append(
            [
                hex(ip),
                vm.xmm(1),
                vm.xmm(6),
                vm.xmm(7),
                vm.xmm(9),
                vm.xmm(10),
                vm.xmm(14),
                vm.peek(PACKET + 0x289, 1)[0],
                i32(vm.peek(vm.reg_get("rsp") + 0x58, 4)),
            ]
        )

    for site in (0x6A1064, 0x6A10AC, 0x6A1146, 0x6A1198, 0x6A11D0):
        vm.uc.hook_add(u.UC_HOOK_CODE, point, begin=site, end=site)
    return vm


def status(vm):
    return [vm.fp(BALANCE + i) for i in (0, 4, 12, 16)] + [vm.peek(BALANCE + 8, 1)[0]]


def mount(vm, initial, recover):
    vm.put(GAUGE + 8, q(VITAL))
    vm.put(VITAL + 0x150, q(VITAL))
    vm.put(GAUGE + 0x218, p32(4))
    vm.put(BALANCE, f(initial) + f(1000) + bytes(16))
    vm.put(vm.rule, bytes([recover]))
    check(
        vm.run(0x18C238, rcx=GAUGE) == BALANCE and vm.run(0x174100, rcx=GAUGE) == ACTOR,
        "ordinary owner SF gauge",
    )
    check(
        vm.val(ACTOR + 0xAB94) == 0 and vm.peek(GAUGE + 0x238, 1) == b"\0",
        "player without passive recovery",
    )
    vm.ign = []


def payment(vm, h, prior, coating=False):
    enabled = vm.peek(BANK + 0xDE, 1)[0] != 0
    amount = 0.0
    factor = 1.0
    motion = None
    paid = 0.0
    if enabled:
        audit = {row[0]: row for row in vm.ign}
        check("0x6a1146" in audit and "0x6a1198" in audit, ("source branch", vm.ign))
        conditional = audit["0x6a1146"][7]
        from ki_cost import i16

        physical = (
            conditional
            and not (int.from_bytes(h[:8], "little") >> 38 & 1)
            and (coating or vm.val(VITAL + 0x188) & 2)
        )
        motion = i16(h, 16 if physical else 18)
        amount = fl(fl(fl(motion * fl(0.01)) * 500) * fl(vm.cfg[0x35F9] * fl(0.001)))
        check(amount > 0, "positive motion")
        same(audit["0x6a1146"][3], amount, ("request", motion, physical, vm.ign))
        paid = min(amount, prior[0])
        same(audit["0x6a1198"][1], paid, "limited payment")
        factor = fl(1 + fl(fl(vm.cfg[0x456B] * fl(0.001)) * fl(paid / amount)))
        same(audit["0x6a1198"][2 if paid < amount else 5], factor, "scaled gain")
    else:
        check(not any(x[0] == "0x6a1198" for x in vm.ign), "no charge")
    cur = status(vm)
    check(cur[0] == prior[0] and cur[1] == prior[1], "deferred")
    if enabled:
        same(cur[2], -paid if paid else 0.0, "single pending payment")
        same(cur[3], fl(-paid / 10) if paid else 0.0, "debit rate")
    else:
        check(cur == prior, "unchanged")
    return [motion, amount, paid, factor]


def advance(vm, frames):
    values = []
    for _ in range(frames):
        current, maximum, pending, step, mode = status(vm)
        check(not mode and step <= 0, "ordinary scheduler")
        delta = max(pending, step)
        remaining = fl(pending - delta)
        rate = step if pending < step else 0.0
        vm.run(0x18BD44, rcx=GAUGE, xmm1=1.0, limit=400000)
        got = status(vm)
        check(
            got == [min(maximum, max(0.0, fl(current + delta))), maximum, remaining, rate, 0],
            ("one update", current, pending, step, got),
        )
        values.append(got[0])
    return values


def impact(vm, r, h, *, move=None, coating=False, receiver=None):
    before = status(vm)
    vm.ign = []
    result = {}

    def after(vm, res):
        if receiver:
            result["channel"] = receiver.deposit(vm)
        result["payment"] = payment(vm, h, before, coating)
        result["scheduled"] = status(vm)
        vm.run(0x93B6C2, 0x93B712, r13=PACKET, r15=0, limit=400000)
        result["credited"] = status(vm)
        check(result["scheduled"][1:] == result["credited"][1:], "credit preserves schedule")
        check(before[0] <= result["credited"][0] <= before[1], "credit clamp")
        if not vm.peek(vm.rule, 1)[0]:
            check(result["scheduled"] == result["credited"], "disabled recovery")

    z = strike(vm, r, h, move=move, settle=after)
    result.update(before=before, output=z[4][:3])
    return result


def main():
    vm = enable(init())
    rows = []
    for name in (WATER, REN):
        key = vm.scenes["entries"][name]["templates"][0]["hit"]
        for mode, balance, recover in (
            ("disabled", 500, True),
            ("paid", 500, True),
            ("paid", 10, True),
            ("paid", 0, True),
            ("paid", 1000, True),
            ("paid", 500, False),
            ("coated", 500, True),
            ("flagged", 500, False),
        ):
            arm(vm, key.split("/")[0])
            mount(vm, balance, recover)
            vm.put(BANK + 0xDE, bytes([mode != "disabled"]))
            if mode == "coated":
                imbue(vm, 1, 1.0)
            if mode == "flagged":
                vm.put(VITAL + 0x188, p32(vm.val(VITAL + 0x188) | 2))
            z = impact(vm, *lookup(vm, key), coating=mode == "coated")
            z.update(series=advance(vm, 12), mode=mode, name=name, recover=recover)
            check(status(vm)[2:] == [0.0, 0.0, 0], "exhausted after 12")
            rows.append(z)
            print(
                name,
                mode,
                balance,
                recover,
                z["output"],
                z["payment"],
                z["credited"][0],
                status(vm)[0],
                flush=True,
            )
    check([z["output"][2] for z in rows[:3]] == [395, 820, 422], "water control")
    for i in (0, 8):
        check(
            rows[i + 1]["credited"][0] > 500
            and rows[i + 5]["credited"][0] == 500
            and rows[i + 4]["credited"][0] == 1000,
            "controlled recovery",
        )
    write(
        "ignition.json",
        dict(
            scope="Single contact. BANK +DE and setting 15 independently supplied. Ordinary gauge, no periodic replenishment. Coating and action flag are independent controls.",
            rows=rows,
        ),
    )
    write("ignition-native.json", vm.receipt())
    print("PASS", len(rows))


if __name__ == "__main__":
    main()
