"""Candidate displacement references for a small set of gameplay fields."""

import sys
from contextlib import redirect_stdout

from lab import WORK, Image, p32


def main():
    im = Image()
    out = WORK / "review"
    out.mkdir(exist_ok=True)
    import os

    limits = os.environ.get("FIELD_RANGE", "0/ffffffff").split("/")
    start, end = (int(x, 16) for x in limits)
    for key in sys.argv[1:]:
        off = int(key, 16)
        import capstone

        md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        with (out / ("field-" + key + ".txt")).open("w", encoding="utf8") as f, redirect_stdout(f):
            for a in im.find(p32(off)):
                if not start <= a < end:
                    continue
                entry = im.fnat(a)
                if not entry:
                    print("unlisted", hex(a), im.at(a - 12, 24).hex(" "))
                    continue
                if a - entry > 0x40000:
                    continue
                for addr, size, mn, op in md.disasm_lite(
                    im.at(entry, min(a + 10, im.fn[entry]) - entry), entry
                ):
                    if addr <= a < addr + size and hex(off) in op:
                        print(hex(off), hex(entry), hex(addr), mn, op)
                        break
        print(key, "complete")


if __name__ == "__main__":
    main()
