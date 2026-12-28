"""Unbuffed direct contacts as a matched, equipment-sensitive control for the fixed library."""

from collections import Counter

from lab import check, digest, i32, u32, write
from machine import STATE
from scene_contact import INVENTORY, VITAL, arm, init, lookup, natural, strike


def select_prepared(vm, names=None):
    for k, s in vm.scenes["entries"].items():
        if s["mode"]["kind"] != "fixed_contacts":
            continue
        if names is not None and k not in names:
            continue
        yield k, s


def direct(vm, entry, setup=None, *, strict=True):
    code = entry["templates"][0]["hit"].split("/")[0]
    if setup is None:
        arm(vm, code)
    else:
        setup(vm, code, entry)
    info = vm.weapon_info[code]
    expected = vm.val(STATE + 0x24)
    records = []
    other = []
    move = None
    gear = digest(vm.peek(INVENTORY, 0x1EE8))
    for j, t in enumerate(entry["templates"]):
        if t["packet"]["kind"] != "prepared_actor":
            other.append(j)
            continue
        check(t["landed"] and t["guard"] and t["scored"], ("entry guards", t["id"]))
        k = t["hit"]
        r, h = lookup(vm, k)
        if r[0] != vm.prior:
            move = natural(vm, r[0], vm.prior, vm.kind, VITAL)
            vm.prior = r[0]
        z = strike(vm, r, h, move=move)
        slot, raw = vm.source[1:]
        x = vm.packet
        p = [u32(x, 8), i32(x, 0x14), u32(x, 0x18), u32(x, 0x13C), u32(x, 0x140), u32(x, 0x144)]
        check(z[0] == p[0] and u32(x, 0x148) == int(z[2], 16), "constructor")
        check(z[4][2] == z[4][0] + z[4][1], "integral sum")
        if strict:
            chosen = 5 if int.from_bytes(h[:8], "little") & (1 << 39) else 0
            at = STATE + 0x24 + chosen * 64
            check(
                slot == chosen
                and raw == vm.val(at) + vm.val(at + 8)
                and p[4] == p[5] == info["style"]
                and int(z[2], 16) == vm.kind,
                ("wrong owner", k, slot, raw, expected, p, z[2]),
            )
        records.append([j, k, slot, raw, p, z])
    check(
        digest(vm.peek(INVENTORY, 0x1EE8)) == gear == digest(vm.peek(VITAL + 0x590, 0x1EE8)),
        "owner inventory changed",
    )
    return dict(
        code=code,
        weapon=info["item"],
        attack=expected,
        inventory=gear,
        records=records,
        projectiles=other,
        subtotal=sum(r[-1][4][2] for r in records),
    )


def main():
    vm = init()
    out = {}
    first = None
    tally = Counter()
    for k, s in select_prepared(vm):
        print("test", k, flush=True)
        v = direct(vm, s)
        if first is None:
            first = (k, s, v)
        out[k] = v
        for j, h, slot, raw, p, z in v["records"]:
            tally.update(["local"])
            if slot == 5:
                tally.update(["alternate_record"])
            if raw != z[0]:
                tally.update(["replaced"])
            if z[4][2] == 0:
                tally.update(["zero"])
            if z[4][1] > 0:
                tally.update(["element"])
            if raw == z[0]:
                tally.update(["unchanged"])
        tally.update(
            {"projectiles": len(v["projectiles"]), "complete_direct": int(not v["projectiles"])}
        )
    k, s, v = first
    check(v == direct(vm, s), "first build revisited")
    print("tally", tally, flush=True)
    check(
        len(out) == 117
        and tally["local"] == 155
        and tally["projectiles"] == 16
        and tally["complete_direct"] == 103,
        "fixed template inventory",
    )
    write(
        "scene-direct.json",
        dict(
            scope="One generated weapon per style and family. All declared fixed direct contacts in order. No armor, extra buff, defender settlement, hit timing or conditional scenario score. Projectiles tracked separately.",
            columns="ordinal row held getter selected response".split(),
            selected="attack element power element_flags style alternate".split(),
            response="input keys kind tags channels raw".split(),
            tally=dict(tally),
            rows=out,
        ),
    )
    write("scene-direct-native.json", vm.receipt())


if __name__ == "__main__":
    main()
