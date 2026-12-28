"""Current owned-weapon inputs on historical local rows and newly cataloged skills."""

from equipment import INVENTORY
from ki_cast import bind
from lab import check, digest, u16, write
from machine import ACTOR, STATE, q
from motion_index import split_binding
from polish import activate, fire, natural
from scene_weapons import bridge, equip
from status_factory import permit, pointer
from sustain_profile import VECTOR, action
from water_loadout import VITAL, build_lab, context

ADDED = [
    (0x158, 25361, 451, 0x4449),
    (0x10F, 25617, 647, 0x6BBD),
    (0x19F, 25594, 726, 0x18B9),
    (0x139, 25314, 231, 0x571E),
    (0x184, 25603, 221, 0xC62E),
]


def init():
    return inventory_bridge(build_lab())


def inventory_bridge(vm):
    vm.resources = split_binding()[2]
    vm.buffer(VECTOR, 0x20000)
    permit(vm, 0x32DF78)
    from machine import NODE

    check(
        pointer(vm, ACTOR + 8) == NODE + 0xA000 and pointer(vm, NODE + 0xA000) == 0xB3FA90,
        "position getter",
    )
    vm.put(NODE + 0xA010, q(0xB3FAA0))
    check(vm.run(0x165F40, rcx=ACTOR) == ACTOR + 0x130, "basis getter")
    bridge(vm)
    return vm


def arm(vm, code):
    info = vm.weapon_info[code]
    style = info["style"]
    result = equip(vm, code)
    entry = vm.resources[code][2]
    rows, ids = bind(vm, entry, style)
    vm.kind = int(info["token"], 16)
    vm.transition_kind = vm.kind
    vm.code = code
    context(vm, False, 0.0, False, first=True)
    check(
        vm.val(VITAL + 0x2C) == vm.val(VITAL + 0x2470) == style
        and vm.peek(VITAL + 0x590, 0x1EE8) == vm.peek(INVENTORY, 0x1EE8),
        "selected owner school and items",
    )
    check(vm.val(STATE + 0x24) > 0 and vm.val(STATE + 0x1C) > 0, "rebuilt resources")
    return result


def lookup(vm, k):
    code, action_id, index = k.split("/")
    check(code == vm.code and len(vm.cast_ids[int(action_id)]) == 1, "unique active action")
    r = vm.cast_rows[vm.cast_ids[int(action_id)][0]]
    h = r[1][int(index)]
    data = vm.scenes["hits"][k]
    check(
        digest(h) == data["sha256"] and r[4][0][int(index)] == data["direct_ref"],
        ("current contact", k),
    )
    return r, h


def strike(vm, r, h, *, move=None, settle=None):
    check(r[0] and h in r[1], "current row")
    if move is None:
        move = natural(vm, r[0], vm.prior, vm.kind, VITAL)
        vm.prior = r[0]
    a = activate(vm, h, move, VITAL)
    check(not a["active"], "neutral Arts")
    hit = fire(vm, h, dispatch=False, owner=VITAL, settle=settle)
    return [hit["input"], hit["keys"], hit["kind"], hit["tags"], hit["value"][:7], hit["raw"]]


def main():
    vm = init()
    out = []
    for suffix, number, sub, k in ADDED + ADDED[:1]:
        code = hex((6 << 32) | suffix)
        arm(vm, code)
        idx = vm.cast_ids[number]
        check(len(idx) == 1, "unique addition")
        r = vm.cast_rows[idx[0]]
        check(r[4][0] == (sub,) or list(r[4][0]) == [sub], "added contact selector")
        check(u16(r[0], 0xDC) == k, "added current skill")
        h = r[1][0]
        cost, flag = action(vm, r, owner=VITAL)
        attack = vm.val(STATE + 0x24)
        z = strike(vm, r, h)
        print(code, number, hex(k), attack, cost, z[:4], z[4], vm.source[1:], flush=True)
        check(
            vm.source[1:] == [0, attack] and z[0] == attack and int(z[2], 16) == vm.kind,
            "equipped attack",
        )
        out.append([code, number, sub, k, digest(r[0]), digest(h), attack, cost, z])
    check(out[0] == out[-1], "weapon reload")
    write(
        "scene-contact.json",
        dict(
            scope="Current original weapon seed and direct skill row, one primary weapon, no armor, controlled points, guaranteed contact, no trigger timing or performance inference.",
            columns="resource action local_contact skill parameter_sha256 hit_sha256 attack cost response".split(),
            response="input keys kind tags channels raw".split(),
            rows=out[:-1],
        ),
    )
    write("scene-contact-native.json", vm.receipt())


if __name__ == "__main__":
    main()
