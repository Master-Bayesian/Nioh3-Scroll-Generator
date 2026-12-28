"""Private call sites, jump candidates and aligned vtable references of selected functions."""

import sys
from contextlib import redirect_stdout

from lab import WORK, Image, hits


def main():
    g = Image()
    out = WORK / "review"
    out.mkdir(exist_ok=True)
    queries = [int(a, 16) for a in sys.argv[1:]]
    refs = g.refs(queries)
    for d in queries:
        with (
            (out / ("xref-" + format(d, "x") + ".txt")).open("w", encoding="utf8") as f,
            redirect_stdout(f),
        ):
            for a, b in g.sections.values():
                for pos in hits(b, (d + 0x7FF608570000).to_bytes(8, "little")):
                    if pos % 8 == 0:
                        print("qword", hex(a + pos))
            for x in refs.get(d, []):
                print("candidate", hex(x), hex(g.fnat(x) or 0), g.at(x - 12, 20).hex(" "))
        print(hex(d), len(refs.get(d, [])), flush=True)


if __name__ == "__main__":
    main()
