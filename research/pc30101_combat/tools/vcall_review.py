"""Index possible virtual dispatch sites at one gameplay method offset. Instruction windows stay private."""

import sys

from lab import WORK, Image, p32


def main():
    im = Image()
    for k in sys.argv[1:]:
        d = int(k, 16)
        rows = []
        for addr in im.find(p32(d)):
            if not im.lo + 12 <= addr < im.hi - 4:
                continue
            for before in (2, 3):
                raw = im.at(addr - before, before)
                if (
                    raw[0] != 0xFF
                    or raw[1] & 0xF8 not in (0x90, 0xA0)
                    or (raw[1] & 7 == 4) != (before == 3)
                ):
                    continue
                loc = addr - before
                if 0x40 <= im.at(loc - 1, 1)[0] < 0x50:
                    loc -= 1
                op = next(im.dis(loc, addr + 4), None)
                if op and op.size == addr + 4 - loc and op.mnemonic in ("call", "jmp"):
                    rows.append(
                        f"{hex(im.fnat(loc) or 0)} {hex(loc)} {op.mnemonic} {op.op_str} {im.at(loc - 10, 10).hex(' ')}"
                    )
        (WORK / "review" / f"vcall-{k}.txt").write_text("\n".join(rows) + "\n", encoding="utf-8")
        print(k, len(rows))


if __name__ == "__main__":
    main()
