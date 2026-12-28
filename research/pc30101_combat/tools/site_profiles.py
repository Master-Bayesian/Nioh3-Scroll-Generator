"""Placed role-four profiles with explicit boundaries for state and scheduling."""

from collections import Counter

import unicorn as u
from encounter_levels import PLACE
from lab import check, u32, write
from machine import Lab, q
from motion_index import compact
from placed_enemy import A, prepare
from status_factory import permit
from vitals import bind, limits

SAVE = 0x41600000


def setup(vm):
    bind(vm)
    vm.buffer(SAVE, 0x10000)
    vm.constant(0x4EBA0C8, q(SAVE), "unmarked objective and area state")
    vm.put(SAVE + 8, q(SAVE + 0x1000))
    for off in (0xA0, 0x408):
        h = SAVE + 0x1000 + off
        sentinel = SAVE + 0x4000 + off
        vm.put(h + 8, q(sentinel))
        vm.put(h + 0x18, q(sentinel + 0x40))
        vm.put(sentinel, q(sentinel) * 2)
        vm.put(sentinel + 0x40, q(sentinel) * 2)
    tree = SAVE + 0x8000
    vm.constant(0x48F3848, q(tree), "no active alternate flags")
    vm.put(tree + 0x78, q(tree + 0x100))
    vm.put(tree + 0x100, q(tree + 0x100) * 3)
    vm.put(tree + 0x119, b"\x01")
    for ip in (
        0x5383AC,
        0x58F470,
        0x213288,
        0x58F570,
        0xA8CDF8,
        0x1F087C,
        0x1F49CC,
        0x1F4A08,
        0x1BDD4A8,
        0x1BDD4C0,
        0x1BDD586,
        0x2307BA4,
    ):
        permit(vm, ip)
    vm.events = []

    def external(uc, ip, size, ctx):
        from status_factory import pointer

        sp = vm.reg_get("rsp")
        back = pointer(vm, sp)
        check(
            ip == 0x2307BA4 and vm.reg_get("rcx") == A and back in (0x6F64F3, 0x6F652F),
            ("unrecognized status request", back),
        )
        vm.events.append(hex(back))
        vm.reg_set("rsp", sp + 8)
        vm.reg_set("rip", back)

    vm.uc.hook_add(u.UC_HOOK_CODE, external, begin=0x2307BA4, end=0x2307BA4)


def main():
    vm = Lab()
    setup(vm)
    out = []
    cover = Counter()
    for (i, k), r in vm.sites.items():
        src, _, levels, active, detail = vm.atlas.resolve(i, k, r)
        j = vm.by_id[u32(r, 4)]
        if not levels or u32(vm.templates[j], 104) & 2:
            continue
        data = []
        try:
            initial = None
            (m,) = vm.atlas.files[i]
            vm.put(A + 0xF8, q(PLACE))
            vm.put(PLACE, r)
            for grade in (None, 9):
                vm.events.clear()
                v = prepare(vm, (i, k), grade=grade)
                group = vm.run(0x5383AC, rcx=A)
                check(
                    v[0] == j
                    and v[1] == m
                    and group == (r[35] if 1 <= r[35] <= 5 else u32(vm.templates[j], 132))
                    and v[2] == levels[-1],
                    ("bindings", i, k, j, v[:4], group),
                )
                values = limits(vm, group=group)
                check(
                    values[3] == values[0] and values[0] >= 1 and values[1] >= 0,
                    ("limit", i, k, values),
                )
                if initial is None:
                    initial = v[:6] + [group, list(vm.events)]
                else:
                    check(initial == v[:6] + [group, list(vm.events)], "independent profile source")
                data.append([values[0], values[1], v[-1][2], v[-1][3]])
        except Exception:
            print("site", i, k, j, hex(u32(r, 8)), hex(u32(r, 156)), hex(u32(r, 160)), flush=True)
            raise
        out.append([i, k, u32(r), initial[6], initial[4], initial[5], initial[7], *data])
        for key, x in (
            ("status_request", initial[7]),
            ("hp_changes", data[0][0] != data[1][0]),
            ("ki_changes", data[0][1] != data[1][1]),
            ("selector", initial[4][5]),
            ("save_dependent", r[156] & 2 or u32(r, 160) & 0x100 or r[9] & 8),
        ):
            cover[key] += int(bool(x))
        if len(out) % 1000 == 0:
            print(len(out), cover, flush=True)
    print("done", len(out), cover, flush=True)
    check(len(out) == 8657 and len(set(z[2] for z in out)) == 8657, "static actors")
    result = compact("site-profiles", out)
    write(
        "site-profile-scope.json",
        dict(
            binding=result,
            sites=len(out),
            coverage=cover,
            scope="Difficulty 4, no selected increment, actor role 4. No external spawn profile, one session entry, no objective or area history. Any requested status is reported before application. The placement can override the template class.",
            columns="ordinal row id class flags placement pending_status off enabled_9".split(),
            values="hp_limit ki_limit attack_input defense_input".split(),
        ),
    )
    write("site-profiles-native.json", vm.receipt())


if __name__ == "__main__":
    main()
