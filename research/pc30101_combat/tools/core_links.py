"""Find candidate cross-table links for summoned actors. Record match counts separately from semantics."""

from collections import defaultdict

from lab import MAGIC, WORK, Archive, u16, u32
from targets import rows as templates


def main():
    ar = Archive()
    rows = ar.rows(216, 84, 96)
    items = {u16(r, 0x152): r for r in ar.rows(282, 416)}
    core_id = {u16(r, 0x180): k for k, r in items.items() if r[0x182] == 9 and u16(r, 0x180)}
    columns = {f"core_{j:x}": [u32(r, j) for r in rows] for j in (0, 4, 8, 12, 16, 24, 28, 32, 48)}
    columns["item"] = [core_id[u16(r, 12)] for r in rows]
    for j in (0, 4, 0x58, 0x68, 0x9C, 0xA0, 0xAC, 0xB0, 0x180):
        columns[f"yang_{j:x}"] = [u32(items[u16(r, 24)], j) if u16(r, 24) else 0 for r in rows]
    sets = {k: set(values) - {0, 65535, 0xFFFFFFFF} for k, values in columns.items()}
    keys = {k: v for k, v in sets.items() if len(v) > 30}
    result = defaultdict(list)
    for member, b in enumerate(ar.members):
        if not b.startswith(MAGIC) or len(b) < 8:
            continue
        n = u32(b, 4)
        if n < 32:
            continue
        if member == 1155:
            raw = templates(ar)
        elif (len(b) - 8) % n:
            continue
        else:
            raw = ar.rows(member)
        stride = len(raw[0])
        if not 2 <= stride <= 4096:
            continue
        for w, read in ((2, u16), (4, u32)):
            for idx in range(0, stride - w + 1, w):
                dist = set(read(row, idx) for row in raw)
                if len(dist) < 25:
                    continue
                for k, src in keys.items():
                    if w == 2 and max(src) > 65535:
                        continue
                    common = dist & src
                    if len(common) * 2 < len(src):
                        continue
                    sought = columns[k][45]
                    if not sought or sought not in common:
                        continue
                    result[k].append(
                        [
                            len(common),
                            member,
                            hex(idx),
                            w,
                            len(dist),
                            [j for j, r in enumerate(raw) if read(r, idx) == sought][:8],
                        ]
                    )
    with (WORK / "review" / "summon-candidates.txt").open("w", encoding="utf8") as stream:
        for k, src in keys.items():
            print(k, len(src), hex(columns[k][45]), len(result[k]), file=stream)
            for item in sorted(result[k], reverse=True):
                print(item, file=stream)
            print(
                k,
                len(src),
                hex(columns[k][45]),
                len(result[k]),
                sorted(result[k], reverse=True)[:5],
            )


if __name__ == "__main__":
    main()
