"""Identify and verify references to a selected small gameplay variable or table."""

import re
import sys

from lab import WORK, Image, i32


def main():
    image = Image()
    ranges = [(int(s.split("+")[0], 16), int(s.split("+")[1], 16)) for s in sys.argv[1:]]
    out = {a: [] for a, _ in ranges}
    for m in re.finditer(rb"[\x05\x0d\x15\x1d\x25\x2d\x35\x3d]", image.text[:-5]):
        i = m.start()
        base = image.lo + i + 5 + i32(image.text, i + 1)
        for a, n in ranges:
            if not a - 4 <= base < a + n:
                continue
            for k in range(1, 8):
                start = image.lo + i - k
                ins = next(iter(image.dis(start, start + 16)), None)
                if not ins or "rip" not in ins.op_str:
                    continue
                if ins.address + ins.disp_offset != image.lo + i + 1:
                    continue
                target = ins.address + ins.size + ins.disp
                if not a <= target < a + n:
                    continue
                owner = image.fnat(start)
                if owner and not any(x.address == start for x in image.dis(owner, start + 16)):
                    continue
                out[a].append(f"{target:x} {owner or 0:x} {start:x} {ins.mnemonic} {ins.op_str}")
                break
    for a, rows in out.items():
        (WORK / "review" / f"rip-{a:x}.txt").write_text("\n".join(rows) + "\n", encoding="utf-8")
        print(hex(a), len(rows), rows[:3])


if __name__ == "__main__":
    main()
