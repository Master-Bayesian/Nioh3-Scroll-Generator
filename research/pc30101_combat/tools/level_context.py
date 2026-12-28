"""Priority controls for scene, saved interval and explicit local level sources."""

from collections import Counter

from encounter_levels import (
    HEAD,
    OBJECT,
    PLAYER,
    RULES,
    SESSION,
    Atlas,
    Lab,
    caps,
    configure,
    run,
)
from explore import texts
from geography import Origin
from lab import Archive, check, p16, p32, u16, u32, write
from machine import q
from motion_source import i16
from status_factory import permit


def force(vm, m, value):
    marker = HEAD + 0x80
    vm.put(HEAD, q(marker) if value else q(HEAD))
    vm.put(marker, q(HEAD))
    vm.put(marker + 0x10, q(OBJECT))
    vm.put(OBJECT + 0x120, p32(u16(m, 344)))
    vm.put(OBJECT + 0x3A, p16(value))


def main():
    vm = Lab()
    a = Atlas(vm.ar)
    configure(vm, a)
    for addr in (0x5877B4, 0x1AF0F38):
        permit(vm, addr)
    floors = caps(vm)
    check(
        floors[:21] == [0] * 21
        and floors[21:100] == list(range(25, 1586, 20))
        and floors[100] == 1600,
        "piecewise",
    )
    ms = a.missions
    art = Archive(17)
    ui = dict(texts(art[861]))
    labels = {hex(k): ui[k] for k in (0x1B63F59, 0x19D4831, 0x19B58C3, 0x1A0494F)}
    help_ui = dict(texts(art[357]))
    from lab import digest

    label = help_ui[0x42B1C95]
    check(
        all(t in label for t in ("提高建议等级", "仁王的旅途", "体力", "攻击力", "防御力")),
        "help tokens",
    )
    labels["help_0x42b1c95_sha256"] = digest(label.encode("utf-8"))
    print("labels", list(labels.values())[:4], flush=True)
    candidates = Counter()
    samples = {}
    coverage = Counter()
    for i, j, r, _ in a.places:
        src, x, lv, add, meta = a.resolve(i, j, r)
        m = ms[a.files[i][0]]
        d = i16(r, 214)
        if not lv:
            for v in (13, 1289):
                if src == Origin.OVERRIDE:
                    vm.put(SESSION + 0x3024, p16(v))
                else:
                    vm.put(SESSION + 0x64, p32(u16(ms[68], 344)) if v > 13 else p32(0))
                actual = run(vm, m, r, 4, 25)
                expected = max(1, d + (v if src == Origin.OVERRIDE else (1025 if v > 13 else 1)))
                check(actual == expected, ("context", src, i, j, v, actual, expected, meta))
                candidates[src.value] += 1
                vm.put(SESSION + 0x64, p32(0))
                vm.put(SESSION + 0x3024, p16(0))
        if src not in samples and u16(m, 346) != 2 and not (u32(m, 64) & 0x5000000):
            samples[src] = (i, j, r, m, lv)
        if lv and not add and src == Origin.MISSION:
            coverage[a.files[i][0]] += 1
    print("inputs", candidates, coverage, list(samples), flush=True)
    check(sum(candidates.values()) == 720 and sum(coverage.values()) == 96, "unresolved controls")
    mission = a.missions[68]
    test = []
    for j, offset, v in [(146, 0x2C18, 551), (147, 0x3024, 992), (148, 0x3024, 792)]:
        vm.put(SESSION + offset, p16(v))
        for s in (1, 4):
            vm.put(RULES + 0x1010, p16(s))
            vm.put(PLAYER + 0x7938, p16(25))
            for override in (0, 321):
                force(vm, ms[j], override)
                result = vm.run(0x597E38, rcx=u16(ms[j], 344), rdx=6) & 65535
                check(result == (override or v), ("override", j, s, result, override))
                test.append([j, s, override, result])
        vm.put(SESSION + offset, p16(0))
    force(vm, mission, 0)
    probes = []
    for src in (Origin.SIDE, Origin.MISSION):
        i, j, r, m, lv = samples[src]
        for mode in (0, 1, 2):
            vm.put(RULES + 0x1024, p32(mode) + p32(u16(m, 344)))
            for override in (0, 321):
                force(vm, m, override)
                value = run(vm, m, r, 4, 25)
                base = u16(m, 380) + (0 if u32(m, 64) & 0x800000 else 25)
                expected = (
                    lv[3]
                    if src == Origin.SIDE and mode != 2
                    else max(1, (override or base) + i16(r, 214))
                )
                check(value == expected, ("context modes", src, mode, i, j, value, expected))
                probes.append([i, j, src.value, mode, override, value])
        force(vm, m, 0)
        vm.put(RULES + 0x1024, bytes(8))
    print("priority", probes, flush=True)
    write(
        "level-context.json",
        dict(
            scope="Synthetic session precedence controls. No scene scheduling inferred for the 360 positions.",
            labels=labels,
            implicit_checks=candidates,
            fixed_missions=coverage,
            stage_checks=test,
            stage_columns="mission stage forced output".split(),
            samples=probes,
            sample_columns="ordinal row route mode forced output".split(),
            calls=dict(vm.handle_counts),
        ),
    )
    write("level-context-native.json", vm.receipt())


if __name__ == "__main__":
    main()
