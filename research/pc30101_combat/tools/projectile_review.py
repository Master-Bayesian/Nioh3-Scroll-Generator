"""Bounded local table views to distinguish spell origin from entity identity."""

from contextlib import redirect_stdout

from lab import WORK, Archive, i32, u16, u32
from motion_index import split_binding


def main():
    ar = Archive()
    out = WORK / "review"
    out.mkdir(exist_ok=True)
    bank, tab, entries, _ = split_binding()
    with (out / "spirits.txt").open("w", encoding="utf8") as f, redirect_stdout(f):
        for i, row in enumerate(ar.rows(758, 272, 1655)):
            print(758, i, *(i32(row, k) for k in (20, 24, 28, 32, 36, 60, 64, 68, 108)))
        for j, b in enumerate(ar.rows(282)):
            print(
                282,
                j,
                hex(u16(b, 0x152)),
                hex(b[0x183]),
                hex(u32(b, 0x58)),
                hex(u16(b, 0x15A)),
                hex(u16(b, 0x15C)),
                hex(u16(b, 0x15E)),
            )
        for j, b in enumerate(ar.rows(1359)):
            print(1359, j, *(u16(b, k) for k in range(0x46, 0x4E, 2)))
        for j, b in enumerate(ar.rows(66)):
            print(66, j, b.hex(" ", 4))
        for key in ("common.6", "common.0"):
            entry = entries[key][2]
            for i, b in enumerate(entry.records(7)):
                print(key, i, b.hex(" ", 4))
            for i, b in enumerate(entry.records(1)):
                if u16(b, 12) in (10160, 34038, 34018, 34073):
                    print("parameter", key, i, b.hex(" ", 4))
    from lab import hits, p32

    with (out / "water.txt").open("w", encoding="utf8") as f, redirect_stdout(f):
        for src, bk in ((3, ar), (1, bank)):
            for i, b in enumerate(bk.members):
                js = hits(b, p32(782823))
                if js:
                    print("entity", src, i, js[:80])
        for i in range(1950, 1955):
            print(282, i, ar.rows(282)[i].hex(" ", 4))
        print("10160", 155, entries["common.0"][2].records(5)[155].hex(" ", 4))
        print("6832", 1, bank[tab["0x6832"]["index"]][208:416].hex(" ", 4))
    print("projectile review complete")


if __name__ == "__main__":
    main()
