"""Identify player resources by current directory names and independent parameter witnesses."""

import json
import struct
from collections import Counter, defaultdict
from dataclasses import dataclass
from pathlib import Path

from lab import OLD, Archive, check, digest, read, u16, u32, write

BIND = OLD / "event-graph-20261111"
MANIFEST = "735ea1bffcdc2c02ae6bcc1fdfb239be27080c86c4b5f2d5588be4b19f9bf1cb"
COMMON = "c0d8e7c532006e105963fe73e796251b24e94ca0db053b4dd380a23cf732dfdb"
TRANSITIONS = (3, 9, 10, 11, 12, 13)
STRIDES = {1: 336, 2: 192, 5: 208, 7: 336, 15: 16, **{k: 128 for k in TRANSITIONS}}


def i16(b, i):
    return struct.unpack_from("<h", b, i)[0]


def cstr(blob, offset):
    check(0 <= offset < len(blob), "string extent")
    return blob[offset : blob.index(b"\0", offset)].decode("ascii")


def directory(bank):
    data = bank.order
    names = [cstr(data, u32(data, 48 + 12 * i)) for i in range(len(bank.members))]
    check(len(set(names)) == len(names) and all(x.startswith("/") for x in names), "LFMO identity")
    return names


def name_reference():
    table = Archive(8)[0]
    check(u32(table) == 0 and u32(table, 4) == 9514, "global directory")
    out = {}
    for i in range(u32(table, 4)):
        at = 8 + i * 8
        value = cstr(table, at + u32(table, at + 4))
        check(u32(table, at) not in out, ("ambiguous mapping", i))
        out[u32(table, at)] = "/" + value
    return out


@dataclass
class Entry:
    index: int
    body: bytes
    sections: list
    count: int

    @classmethod
    def parse(cls, i, b):
        check(len(b) >= 132 and u32(b) == 16, "section header")
        sec = list(struct.iter_unpack("<II", b[4:132]))
        end = 132
        for s, (pos, size) in enumerate(sec):
            check(pos == end and pos + size <= len(b), ("section overlap", i, s, pos, end))
            check(size % STRIDES.get(s, 1) == 0, ("invalid section width", i, s, size))
            end += size
        check(end == len(b), "resource trailer")
        n = u16(b, 136)
        check(sec[1][1] == 336 * n and sec[0][1] >= 64 + 2 * n, ("parameter cardinality", i, n))
        return cls(i, b, sec, n)

    def records(self, s):
        p, z = self.sections[s]
        n = STRIDES[s]
        return [self.body[j : j + n] for j in range(p, p + z, n)]

    def identifiers(self):
        return [u16(b, 12) for b in self.records(1)]

    def groups(self):
        base, size = self.sections[0]
        h = self.body[base : base + size]
        lengths = struct.unpack_from(f"<{self.count}H", h, 64)
        at = 64 + ((2 * self.count + 15) & ~15)
        keys = (2, *TRANSITIONS, 15)
        for k, n in enumerate(lengths):
            end = at + n
            check(end <= len(h), "group span")
            item = []
            for s in keys:
                count = u16(h, at)
                at += 2
                indexes = struct.unpack_from(f"<{count}H", h, at)
                check(
                    all(ix < self.sections[s][1] // STRIDES[s] for ix in indexes),
                    ("invalid ref", self.index, k, s),
                )
                item.append(indexes)
                at += count * 2
            check(at <= end, ("group overrun", k, n))
            yield item, h[at:end]
            at = end
        check(at == len(h), "trailing group bytes")


def player_candidates(bank):
    return {
        i: Entry.parse(i, b)
        for i, b in enumerate(bank.members)
        if len(b) >= 132 and u32(b) == 16 and u32(b, 4) == 132
    }


def old_pins():
    weapon = json.loads(read(BIND / "WEAPON_RESOURCE_MANIFEST.json", MANIFEST))["resources"]
    common = json.loads(read(BIND / "COMMON_RESOURCE_BINDING.json", COMMON))
    check(all(len(r) == 1 for r in weapon.values()), "historical archive witness")
    recs = {k: r[0] for k, r in weapon.items()}
    recs.update({"common." + str(r["category"]): r for r in common})
    check(len(recs) == 26, "reference sets")
    for k, r in recs.items():
        data = read(BIND / "matched-resources" / Path(r["path"]).name, r["sha256"])
        entry = Entry.parse(r["ordinal"], data)
        check(entry.count == r["actions"], "legacy count")
        yield k, r, entry


def source(bank):
    names = directory(bank)
    ref = name_reference()
    tables = {}
    for k, w in ((0x5525, 192), (0x6832, 208)):
        i = names.index(ref[k])
        b = bank[i]
        check(len(b) % w == 0 and u32(b) != 16, ("global stride", k))
        tables[hex(k)] = dict(index=i, width=w, rows=len(b) // w, sha256=digest(b), name=names[i])
    print("globals", [(k, y["index"], y["rows"]) for k, y in tables.items()], flush=True)
    return names, ref, tables


def main():
    bank = Archive(1)
    labels, ref, tables = source(bank)
    reverse = defaultdict(list)
    for k, v in ref.items():
        reverse[v].append(hex(k))
    current = player_candidates(bank)
    print(
        "directories",
        len(current),
        sum(len(v) for v in reverse.values()),
        sum(k in reverse for k in labels),
    )
    index = defaultdict(Counter)
    for i, f in current.items():
        for row in f.records(1):
            index[row][i] += 1
    overview = []
    seen = set()
    for k, r, prev in old_pins():
        exact = Counter()
        for row in prev.records(1):
            exact.update(index.get(row, {}))
        ordered = exact.most_common(3)
        i = labels.index(r["name"]) if "name" in r else ordered[0][0] if ordered else None
        if i is None:
            print("unmatched", k)
            continue
        now = current[i]
        common = len(set(prev.identifiers()) & set(now.identifiers()))
        print(
            k,
            r["ordinal"],
            i,
            prev.count,
            now.count,
            common,
            ordered[:2],
            reverse[labels[i]],
            flush=True,
        )
        seen.add(i)
        overview.append(
            dict(
                key=k,
                index=i,
                old_index=r["ordinal"],
                old_n=prev.count,
                n=now.count,
                ids_in_both=common,
                exact_matches=ordered,
                name=labels[i],
                directory_keys=reverse[labels[i]],
                sha256=digest(bank[i]),
                old_sha256=r["sha256"],
            )
        )
    all_skills = {u16(r, 24) for r in Archive().rows(351, 196)} - {0}
    rest = []
    for i, item in current.items():
        if i in seen:
            continue
        ids = {u16(r, 0xDC) for r in item.records(1)}
        skids = ids & all_skills
        tools = sum(25000 <= k < 26000 for k in item.identifiers())
        if tools or len(skids) > 0:
            rest.append(
                [
                    i,
                    item.count,
                    tools,
                    len(skids),
                    reverse[labels[i]],
                    list(map(hex, sorted(skids)))[:6],
                ]
            )
    print("remaining", len(rest), sorted(rest, key=lambda x: x[3], reverse=True)[:20])
    write("motion-bindings.json", dict(global_tables=tables, sources=overview, candidates=rest))


if __name__ == "__main__":
    main()
