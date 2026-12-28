"""Find local script dispatcher strings and gameplay callbacks in a bounded table."""

import sys

from lab import WORK, Image, hits
from status_factory import PT


def scan(g, start, size):
    for v in range(start, start + size, 8):
        raw = int.from_bytes(g.at(v, 8), "little")
        target = raw - PT
        txt = ""
        if (
            any(b <= target < b + len(t) - 96 for b, t in g.sections.values())
            and not g.lo <= target < g.hi
        ):
            r = g.at(target, 96).split(b"\0", 1)[0]
            if r.isascii() and r.isalnum() or r and all(32 <= x < 127 for x in r):
                txt = r.decode("ascii")
        yield f"{v:x} {target if target > 0 else raw:x} {txt}".strip()


def main():
    g = Image()
    for key in sys.argv[1:]:
        if key.startswith("ascii="):
            print(key, g.at(int(key[6:], 16), 128).split(b"\0", 1)[0])
            continue
        if key.startswith("name="):
            word = key[5:].encode("ascii") + b"\0"
            for start, raw in g.sections.values():
                for offset in hits(raw, word):
                    value = start + offset
                    print(key, hex(value))
                    for addr, data in g.sections.values():
                        for pos in hits(data, (value + PT).to_bytes(8, "little")):
                            print(hex(addr + pos), list(scan(g, addr + pos, 24)))
            continue
        a, b = [int(t, 16) for t in key.split("+")]
        view = list(scan(g, a, b))
        (WORK / "review" / f"strings-{key}.txt").write_text(
            "\n".join(view) + "\n", encoding="utf-8"
        )
        print(key, view[:5])


if __name__ == "__main__":
    main()
