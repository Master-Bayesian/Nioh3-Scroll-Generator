"""Bind projectile prototypes to ordinary archive 14 programs and resolve typed call sites."""

from collections import Counter, defaultdict
from dataclasses import dataclass

from lab import Archive, check, digest, i32, u16, u32, write
from motion_index import compact, motion
from motion_source import directory, name_reference, source
from names import labels

ADD = "Collision::Attack::Add"
NO_ARGS = {
    0x2,
    0x3,
    0x4,
    0x9,
    0xA,
    0xB,
    0xC,
    0xD,
    0xE,
    0xF,
    0x10,
    0x12,
    0x13,
    0x15,
    0x16,
    0x25,
    0x26,
    0x27,
    0x28,
    0x2A,
    0x2B,
    0x32,
    0x33,
    0x34,
    0x36,
    0x38,
    0x52,
}
TWO_ARGS = {0x01, 0x1B, 0x1F, 0x3A, 0x3B, 0x2F}
FOUR_ARGS = {0x05, 0x11, 0x22, 0x23, 0x24, 0x29, 0x2D, 0x3D, 0x3E, 0x30, 0x31}
JUMPS = {0x05, 0x11, 0x22, 0x23, 0x24, 0x30, 0x31}


def advance(b, pc):
    op = b[pc]
    if op == 0x35:
        return pc + 4 + 8 * u16(b, pc + 2)
    if op in (0x2C, 0x2E):
        return pc + 4 + 4 * u16(b, pc + 2)
    if op in TWO_ARGS:
        return pc + 4
    if op in FOUR_ARGS:
        return pc + 6
    if op not in NO_ARGS:
        raise ValueError(("unknown opcode", hex(op), pc))
    return pc + 2


@dataclass
class Program:
    ordinal: int
    data: bytes
    names: dict
    kinds: dict
    payloads: dict
    entry: dict
    start: int
    ops: dict
    jumps: dict
    calls: dict
    literals: int

    @classmethod
    def parse(cls, j, b):
        p = b[0] + 1
        nsym = u16(b, p)
        p += 2
        symbols = []
        for _ in range(nsym):
            size = u16(b, p)
            p += 6
            check(b[p + size] == 0, ("symbol end", j, p, size))
            symbols.append(b[p : p + size].decode("ascii"))
            p += size + 1
        nmap = u16(b, p)
        p += 2
        names = {}
        for _ in range(nmap):
            symbol, cell, scope = [u16(b, p + k) for k in (0, 2, 4)]
            check(
                cell not in names and symbol < nsym and scope == 1,
                ("symbol binding", j, symbol, cell, scope),
            )
            names[cell] = symbols[symbol]
            p += 6
        for _ in range(4):
            p += 2 + 2 * u16(b, p)
        nlits = u16(b, p + 6)
        p += 8
        for _ in range(nlits):
            size = u16(b, p)
            p += 2
            check(b[p + size] == 0, ("literal end", j, p, size))
            p += size + 1
        length = u32(b, p)
        body = (p + 5) & ~1
        check(length == len(b) - body and nmap == nsym, ("program span", j))
        check(
            b[body] == 0x35 and u16(b, body + 2) == nsym + 1,
            ("program", j, p, body, length, len(b), nsym),
        )
        kinds = {}
        payloads = {}
        for cell in range(nsym + 1):
            slot = body + 4 + 8 * cell
            kinds[cell] = u16(b, slot + 4)
            payloads[cell] = u32(b, slot)
        functions = {payloads[i]: names[i] for i, k in kinds.items() if k == 5}
        pc = body
        ops = {}
        jumps = {}
        calls = {}
        while pc < len(b):
            k = b[pc]
            nxt = advance(b, pc)
            check(nxt <= len(b), ("code span", j, pc, nxt))
            ops[pc] = k
            if k in JUMPS:
                jumps[pc] = nxt + i32(b, pc + 2) * (-1 if k == 0x23 else 1)
            if k in (0x1B, 0x1F):
                i = u16(b, pc + 2)
                check(i in names and kinds[i] == (6 if k == 0x1B else 5), ("call", j, pc, i))
                calls[pc] = names[i]
            if k == 0x2F:
                check(u16(b, pc + 2) < nlits, ("literal", j, pc))
            pc = nxt
        check(
            pc == len(b)
            and k == 0x52
            and functions.keys() <= ops.keys()
            and set(jumps.values()) <= ops.keys(),
            ("target", j),
        )
        check(len(functions) == sum(k == 5 for k in kinds.values()), "duplicate entry")
        return cls(j, b, names, kinds, payloads, functions, body, ops, jumps, calls, nlits)

    def adds(self):
        prev = 0
        sites = []
        for pc, op in self.ops.items():
            if self.calls.get(pc) == ADD:
                immediate = i32(self.data, prev + 2) if self.ops[prev] == 0x29 else None
                helper = self.calls.get(prev)
                check(
                    (immediate is None) != (helper is None),
                    ("ambiguous Add operand", self.ordinal, pc),
                )
                sites.append([pc, u16(self.data, pc + 2), immediate, helper])
            prev = pc
        return sites


def catalog(ar):
    bank = Archive(14)
    files = {p: i for i, p in enumerate(directory(bank))}
    lookup = name_reference()
    refs = defaultdict(list)
    table = ar.rows(758, 272, 1655)
    for i, r in enumerate(table):
        key = u32(r, 0x6C)
        if key:
            j = files[lookup[key]]
            refs[j].append([i, hex(u32(r, 0x14)), hex(key)])
    return bank, table, refs


def stats(chosen):
    count = Counter()
    for p in chosen.values():
        count.update(p.ops.values())
    adds = [[j, *site] for j, p in chosen.items() for site in p.adds()]
    return dict(
        members=len(chosen),
        instructions=sum(count.values()),
        native_calls=count[0x1B],
        sub_calls=count[0x1F],
        functions=sum(len(p.entry) for p in chosen.values()),
        branches=sum(len(p.jumps) for p in chosen.values()),
        literals=sum(p.literals for p in chosen.values()),
        add_sites=len(adds),
        with_add=len({r[0] for r in adds}),
        immediate_adds=sum(r[3] is not None for r in adds),
        distinct_immediates=len({r[3] for r in adds if r[3] is not None}),
        indirect_adds=[r for r in adds if r[3] is None],
        opcode_counts={hex(n): count[n] for n in sorted(count)},
    )


def main():
    ar = Archive()
    bank, table, refs = catalog(ar)
    programs = {j: Program.parse(j, b) for j, b in enumerate(bank.members)}
    active = {j: programs[j] for j in sorted(refs)}
    totals = stats(programs)
    linked = stats(active)
    check(list(totals.values())[:6] == [357, 418811, 58293, 8415, 11961, 48162], "program coverage")
    check(
        list(linked.values())[:6] == [308, 374618, 51829, 7812, 10848, 43340], "projectile programs"
    )
    check(
        totals["add_sites"] == 736
        and linked["add_sites"] == 663
        and linked["immediate_adds"] == 661,
        "attack site coverage",
    )
    check({r[0] for r in totals["indirect_adds"]} == {315}, "dynamic site identity")
    files = Archive(1)
    _, _, tab = source(files)
    key = tab["0x5525"]["index"]
    check(key == 277, "attack table binding")
    data = files[key]
    raw = [data[i : i + 192] for i in range(0, len(data), 192)]
    attacks = [[i, *motion(r), r[32], r[152], digest(r)] for i, r in enumerate(raw)]
    modules = []
    for j, p in programs.items():
        calls = p.adds()
        for pc, cell, idx, helper in calls:
            check(
                idx is None and helper or idx is not None and 0 <= idx < len(raw),
                ("unbound Add", j, pc, idx),
            )
            check(p.names[cell] == ADD and p.kinds[cell] == 6, "typed Add")
        modules.append(
            [j, len(refs.get(j, [])), len(p.ops), len(p.entry), len(p.jumps), calls, digest(p.data)]
        )
    mindex = {i: j for j in refs for i, _, _ in refs[j]}
    shots = [
        [i, hex(u32(r, 20)), hex(u32(r, 108)), mindex.get(i), u16(r, 0x3C)]
        for i, r in enumerate(table)
    ]
    by_type = {u32(r, 20): i for i, r in enumerate(table)}
    check(len(by_type) == len(table) and len(mindex) == 624, "prototype binding")
    spell = []
    names = labels()
    for i, b in enumerate(ar.rows(282, 416, 3785)):
        kind = u32(b, 0x120)
        if not kind:
            continue
        row = by_type[kind]
        title = u32(b, 104)
        spell.append(
            [
                i,
                hex(u16(b, 0x152)),
                names["zh"].get(title) or None,
                names["en"].get(title) or None,
                hex(kind),
                row,
                mindex.get(row),
                hex(u16(b, 0x17E)),
            ]
        )
    check(len(spell) == 303, "direct projectile items")
    cover = dict(
        prototypes=len(shots),
        scripted=len(mindex),
        direct_add=sum(bool(modules[j][5]) for j in mindex.values()),
        item_refs=len(spell),
        item_types=len({r[4] for r in spell}),
        item_rows_with_program=sum(r[6] is not None for r in spell),
        item_rows_with_add=sum(r[6] is not None and bool(modules[r[6]][5]) for r in spell),
        item_rows_titled=sum(bool(r[2]) for r in spell),
        globals=len(attacks),
    )
    check(cover["direct_add"] == 546, "direct prototype scope")
    meta = compact(
        "projectile-mapping",
        dict(
            attack_fields="global physical elemental ki kind flag sha256".split(),
            attacks=attacks,
            module_fields="member refs instructions functions branches add_sites sha256".split(),
            modules=modules,
            add_fields="offset cell immediate helper".split(),
            shot_fields="prototype type resource member source_u16".split(),
            shots=shots,
            item_fields="row key zh en type prototype member status_source".split(),
            items=spell,
        ),
    )
    write(
        "projectile-programs.json",
        dict(
            scope="All member boundaries and typed call sites. A referenced program may test types, wait, delete or start new objects. No hit counts, timings or reachability implied.",
            all_modules=totals,
            linked=linked,
            coverage=cover,
            lookup=meta,
        ),
    )
    print(
        "programs",
        cover,
        {k: v for k, v in linked.items() if k not in ("opcode_counts", "indirect_adds")},
    )


if __name__ == "__main__":
    main()
