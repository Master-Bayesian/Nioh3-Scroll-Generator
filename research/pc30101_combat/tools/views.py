"""Create private per-function views tied to individual REA requests for instruction review."""

import re
import sys
from contextlib import redirect_stdout

from lab import WORK, Image


def main():
    image = Image()
    out = WORK / "review"
    out.mkdir(exist_ok=True)
    requests = {int(x, 16) for x in sys.argv[1:]}
    if not requests:
        requests = {
            int(t.stem, 16) for t in WORK.glob("rea*/*.c") if re.fullmatch("[0-9a-f]+", t.stem)
        }
    n = 0
    for src in sorted(requests):
        dst = out / (format(src, "x") + ".txt")
        if dst.exists():
            continue
        start = image.fnat(src)
        if start is None:
            start = src
            end = src + 128
            for x in image.dis(src, src + 512):
                if x.mnemonic == "int3":
                    end = x.address
                    break
        else:
            end = image.fn[start]
        if end <= start or end - start > 0x20000:
            continue
        with dst.open("w", encoding="utf-8") as f, redirect_stdout(f):
            image.view(start, end)
        n += 1
    print("private instruction views", len(requests), n, flush=True)
    xrefs = image.refs((0xA4EA10, 0x59A4A4, 0x6FC71C, 0x21AA10))

    index = []
    for dst, calls in xrefs.items():
        for addr in calls:
            start = image.fnat(addr)

            if dst == 0x59A4A4:
                if b"\x84\x0b\x00\x00" not in image.at(addr, 56):
                    continue
            elif dst == 0xA4EA10:
                if b"\x2c\x02" not in image.at(addr - 100, 100):
                    continue
            else:
                if (
                    not start
                    or image.fn[start] - start > 0x10000
                    or b"\x50" not in image.at(addr, 100)
                ):
                    continue
                if not any(
                    "byte ptr [" in x.op_str and "+ 0x50]" in x.op_str
                    for x in image.dis(addr, addr + 150)
                ):
                    continue
            index.append((hex(dst), hex(addr), hex(start or 0)))
    print(index[:40])
    (out / "caller-candidates.txt").write_text(
        "\n".join(" ".join(t) for t in index), encoding="utf8"
    )


if __name__ == "__main__":
    main()
