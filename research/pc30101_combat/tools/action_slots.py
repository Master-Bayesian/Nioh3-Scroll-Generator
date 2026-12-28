"""Review possible callers of the action transition callbacks in the selected offline functions."""

from contextlib import ExitStack

import capstone
from lab import WORK, Image


def main():
    im = Image()
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    prefixes = {0x3D, 0x32, 0x5F, 0x6B, 0x70, 0x81, 0xAB, 0x25, 0x4E, 0x6F}
    with ExitStack() as temp:
        files = {
            v: temp.enter_context((WORK / "review" / f"vcall-{v:x}.txt").open("w", encoding="utf8"))
            for v in (0x1A8, 0x1B8, 0x1B0, 0xF8, 0xD8)
        }
        for addr, stop in sorted(im.fn.items()):
            if addr >> 16 not in prefixes or stop <= addr:
                continue
            block = im.at(addr, stop - addr)
            if not any(v.to_bytes(4, "little") in block for v in files):
                continue
            for a, size, mn, op in md.disasm_lite(block, addr):
                if mn not in ("call", "jmp", "mov") or "ptr [" not in op:
                    continue
                for v, f in files.items():
                    if f"+ {hex(v)}]" in op:
                        print(hex(addr), hex(a), mn, op, file=f)
    print("reviewed action slot references")


if __name__ == "__main__":
    main()
