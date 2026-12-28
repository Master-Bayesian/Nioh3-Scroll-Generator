"""Replay bounded event handler blocks on rebuilt mixed-set owners and score a following contact."""

from coating import seen_entries
from event_gear import equip, load_items
from ki_cast import Agent, bind
from lab import check, p32, u16, write
from machine import ACTOR, BANK, STACK, q
from polish import CTRL
from scene_contact import VITAL, init, lookup, strike
from scene_weapons import load_record
from status_factory import mirror, permit, pointer
from status_insert import walk
from water_loadout import context

H = VITAL + 0x2DC0
QUEUE = 0x49600000
CHOICES = ("katana-light", "ninja-type-0-none-quick")


def enable(vm):
    seen_entries(vm)
    vm.allow(0x187814, 0x187A75, "status frame reset")
    vm.buffer(QUEUE, 0x10000)
    for rva in (
        0x580544,
        0x1B3DEFC,
        0x24FBD8,
        0x24F334,
        0x1877D8,
        0x24F448,
        0xA4EA10,
        0x25F243C,
        0x25F2A60,
        0x70B550,
        0x251DAC,
        0x251DF0,
        0x22924E0,
        0x25035C,
    ):
        permit(vm, rva)
    vm.allow(0x1B3DA50, 0x1B3DA6B, "status tree rotation")
    vm.allow(0x1B3FB9A, 0x1B3FBAE, "ordered status iteration")
    vm.allow(0x1BE6004, 0x1BE6065, "style event")
    vm.allow(0x1B3F930, 0x1B3F945, "queue duplicate")
    tables = {
        int(r[0], 16): int(r[1], 16)
        for r in load_record("status-construction")["rows"]
        if r[1].startswith("0x")
    }
    for off in (
        0,
        0x10,
        0x18,
        0x20,
        0x28,
        0x30,
        0x50,
        0x78,
        0xC8,
        0xE0,
        0xE8,
        0xF0,
        0xF8,
        0x100,
        0x108,
    ):
        mirror(vm, 0x3BFBD88, off)
    for k in (0xAE, 0x312, 0x345, 0x16B, 0x3DF):
        for off in (
            0,
            0x10,
            0x18,
            0x20,
            0x28,
            0x30,
            0x38,
            0x40,
            0x48,
            0x50,
            0x78,
            0xC8,
            0xE0,
            0xE8,
            0xF0,
            0xF8,
            0x100,
            0x108,
        ):
            mirror(vm, tables[k], off)
    return vm


def new(vm, style, skip=(), switch=False):
    proof = equip(vm, style, skip, switch)
    return proof, bind_hit(vm, style, switch)


def bind_hit(vm, style, switch=False):
    entry = vm.scenes["entries"][CHOICES[style]]
    hit = entry["templates"][0]["hit"]
    code = hit.split("/")[0]
    vm.code = code
    vm.kind = int(vm.weapon_info[code]["token"], 16)
    vm.transition_kind = vm.kind
    bind(vm, vm.resources[code][2], style)
    check(vm.peek(BANK + 0x8B9, 1)[0] == int(switch), "rebuilt switch eligibility")
    context(vm, False, 0.0, False, first=True)
    vm.put(ACTOR + 0x3B0, q(CTRL))
    vm.put(CTRL + 0x1C0, p32(style))
    vm.put(CTRL + 0x380, b"\0")
    vm.put(H + 0x380, q(QUEUE) * 2 + q(QUEUE + 0x800))
    check(pointer(vm, Agent + 0xE0) == ACTOR and pointer(vm, ACTOR + 0x3A0) == VITAL, "event links")
    return hit


def queued(vm):
    last = pointer(vm, H + 0x388)
    check(QUEUE <= last <= QUEUE + 0x800 and not (last - QUEUE) % 16, "queue bounds")
    return [(u16(vm.peek(i, 2)), pointer(vm, i + 8)) for i in range(QUEUE, last, 16)]


def event(vm, k):
    kw = dict(limit=200000)
    if k == "absorb":
        vm.run(0x5806F1, 0x5808E6, rbp=STACK + 0x49, rsi=ACTOR, r15=VITAL, rdi=0, **kw)
    elif k == "guard":
        vm.run(0x25F2A60, 0x25F2D8C, stack=STACK - 8, stop_sp_delta=-0x138, rcx=Agent, rdx=H, **kw)
    elif k == "evade":
        vm.run(0x25F243C, 0x25F2892, stack=STACK - 8, stop_sp_delta=-0x108, rcx=Agent, **kw)
    elif k == "change":
        vm.run(0x70B6EC, 0x70B70C, rbx=Agent, rdi=VITAL, r13=0, rbp=STACK + 0x100, **kw)
    else:
        raise ValueError(k)


def snapshot(vm, objects):
    return [
        [
            hex(k),
            hex(u16(vm.peek(p + 0x74, 2))),
            vm.fp(p + 0xA8),
            vm.fp(p + 0x20),
            bool(vm.peek(p + 0x15, 1)[0] & 8),
        ]
        for k, p in objects
    ]


def tick(vm, dt=0.0):
    vm.run(0x1877D8, rcx=H)
    vm.put(H + 8, p32(0x1E))  # Retain the isolated owner presentation flags from prime().
    check([vm.fp(H + i) for i in (0x78, 0x7C, 0x80)] == [1.0] * 3, "status reset")
    vm.run(0x210440, rcx=H, xmm1=float(dt), limit=2000000)
    rows = walk(vm, H)
    vm.external_status[VITAL] = set(rows)
    return [snapshot(vm, rows), [vm.fp(H + off) for off in (0x78, 0x7C, 0x80)]]


def main():
    vm = enable(init())
    load_items(vm)
    results = []
    masks = {(r[0], tuple(sorted(r[1]))): r for r in load_record("event-gear")["rows"]}
    for style in (0, 1):
        alt = "guard" if style == 0 else "evade"
        absent = (8,) if not style else (5, 9)
        dip = (4,) if not style else (1,)
        below = (5,) if style else (8,)
        expected = (
            [550, 605, 633, 633, 633, 583, 666, 550, 605, 605],
            [489, 538, 563, 563, 563, 518, 592, 489, 538, 538],
        )[style]
        choices = [
            ((), (), False, 0.0),
            (("absorb",), (), False, 0.0),
            ((alt,), (), False, 0.0),
            (("absorb", alt), (), False, 0.0),
            ((alt, "absorb"), (), False, 0.0),
            (("change",), (), True, 0.0),
            ((alt, "change"), (), True, 0.0),
            (("change",), (), False, 0.0),
            (("absorb", alt), (), False, 400.0),
            ((alt, "absorb"), (), False, 400.0),
            ((alt,), absent, False, 0.0),
            (("absorb",), dip, False, 0.0),
            ((alt,), below, False, 0.0),
            ((), absent, False, 0.0),
            ((), dip, False, 0.0),
            (("absorb", alt, "change"), (), True, 0.0),
            (("absorb",), (), False, -1.0),
            (("absorb", alt), (), False, 1200.0),
        ]
        if style:
            choices.extend(
                [((alt,), (9,), False, 0.0), ((alt,), (5, 6), False, 0.0), ((), (5, 6), False, 0.0)]
            )
        totals = []
        for index, (seq, omit, switch, dt) in enumerate(choices):
            proof, hit = new(vm, style, omit, switch)
            check(proof == masks[style, omit], ("exact mask", index, style))
            path = []
            b = tick(vm)
            check(b == [[], [1.0] * 3], "fresh frame")
            for kind in seq:
                event(vm, kind)
                before = snapshot(vm, queued(vm))
                live = snapshot(vm, walk(vm, H))
                check(bool(before) == (kind == "absorb"), "admission route")
                a = tick(vm)
                check(not queued(vm), "queue drained")
                b = tick(vm) if dt >= 0 else a
                path.append([kind, before, live, a, b])
            expired = []
            if dt > 0:
                expired = [tick(vm, x) for x in (dt, 0.0, 0.0)]
                check(expired[-1] == expired[-2], "reset after expiry")
                b = expired[-1]
            if index in (3, 4, 8, 9, 15):
                race = {p[1]: p[4] for p in b[0] if p[0] == "0x312"}
                check(
                    race
                    == (
                        {"0x280": False}
                        if dt
                        else {"0x280": True, ("0x37d", "0x1f6")[style]: False}
                    ),
                    "effective key",
                )
            if index in (10, 11):
                check(
                    not any(r[0] == "0x312" for r in b[0]), ("missing condition", style, index, b)
                )
            if index >= 18:
                keys = {r[1] for r in b[0]}
                check(
                    ("0x1f6" in keys) == (index == 18) and ("0x4" in keys) == (index == 19),
                    "break apart independent grants",
                )
            r, h = lookup(vm, hit)
            channels = [int(x) for x in strike(vm, r, h)[4][:3]]
            totals.append(channels[2])
            if index < len(expected):
                check(channels[2] == expected[index], (index, style, channels))
            results.append(
                [style, index, proof[-1], list(omit), switch, path, expired, b[1], hit, channels]
            )
        print("totals", style, totals, flush=True)
        check(
            totals[10] == totals[13]
            and totals[11] == totals[14]
            and totals[15] == totals[6]
            and totals[16] == totals[17] == totals[0],
            "route / short-lived controls",
        )
        if style:
            check(
                totals[12] == totals[2] and totals[19] == totals[20],
                "four pieces vs accessory alone",
            )
    write(
        "event-trigger.json",
        dict(
            scope="Entry blocks assume an already successful event. No reaction timing, event probability, equip acquisition, movement or AI. The single early absorption case intentionally scores on the drain tick. Expiry uses synthetic time increments.",
            columns="style case inventory omitted skill_enabled events expiry_frames factors contact channels".split(),
            event_columns="kind pending_at_entry live_at_entry first_frame scoring_frame".split(),
            frame_columns="live factors_78_7c_80".split(),
            live_columns="class source magnitude_a8 time suppressed".split(),
            rows=results,
        ),
    )
    write("event-trigger-native.json", vm.receipt())
    print("PASS", len(results))


if __name__ == "__main__":
    main()
