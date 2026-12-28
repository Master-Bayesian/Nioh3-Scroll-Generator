"""Review selected original control flow and virtual function candidates locally."""

import sys
from contextlib import redirect_stdout

from lab import WORK, Image, hits
from machine import q
from status_factory import PT


def main():
    g = Image()
    out = WORK / "review"
    out.mkdir(exist_ok=True)
    for arg in sys.argv[1:]:
        task, lo, hi = arg.split("-")
        v = int(lo, 16)
        width = int(hi, 16)
        with (out / (arg + ".txt")).open("w", encoding="utf8") as f, redirect_stdout(f):
            if task == "code":
                start = g.fnat(v) or v
                end = min(g.fn.get(start, v + width), v + width)
                a = next(x.address for x in g.dis(start, end) if x.address >= v)
                g.view(a, end)
            elif task == "slot":
                src, data = g.sections[".rdata"]
                for idx in hits(data, q(v + PT)):
                    if idx % 8:
                        continue
                    start = src + idx - width
                    print("candidate", hex(start))
                    for off in range(0, 0x120, 8):
                        d = int.from_bytes(g.at(start + off, 8), "little") - PT
                        print(hex(off), hex(d))
            else:
                raise ValueError(task)
        print(arg, flush=True)


if __name__ == "__main__":
    main()
