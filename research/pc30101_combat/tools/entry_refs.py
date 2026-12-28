"""Private instruction candidates for a selected target's eight actor slots."""

import re

from lab import WORK, Image


def main():
    im = Image()
    starts = sorted(
        {im.fnat(im.lo + m.start()) or 0 for m in re.finditer(rb"\x6b[\xc0-\xff]\x58", im.text)}
        - {0}
    )
    found = []
    for a in starts:
        if a >= 0x3000000 or im.fn[a] - a > 0x40000:
            continue
        lines = list(im.md.disasm_lite(im.at(a, im.fn[a] - a), a))
        for j, (addr, size, op, st) in enumerate(lines):
            if op != "imul" or not st.endswith(", 0x58"):
                continue
            reg = st.split(",")[0]
            for b, z, mn, code in lines[j + 1 : j + 24]:
                if code.startswith(reg + ",") and mn not in ("add", "sub"):
                    break
                if (reg in code and "+ 0x10]" in code and "rsp" not in code) or (
                    "byte ptr [" in code and mn.startswith("mov") and "0x10]" in code
                ):
                    found.append(f"{a:x} {addr:x} {b:x} {mn} {code}")
    (WORK / "review" / "actor-slots.txt").write_text("\n".join(found), encoding="ascii")
    print(len(starts), len(found))
    print("\n".join(x for x in found if "mov byte" in x)[:1024])


if __name__ == "__main__":
    main()
