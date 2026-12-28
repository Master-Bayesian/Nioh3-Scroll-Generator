"""Find candidate Ki comparison leaves for manual validation against the actor model."""

from contextlib import redirect_stdout

from lab import WORK, Image


def main():
    im = Image()
    found = {}
    for prefix in ("f30f10", "0f2e", "0f2f"):
        for i in range(8):
            for a in im.find(bytes.fromhex(prefix) + bytes((0x41 + 8 * i, 20))):
                code = list(im.md.disasm_lite(im.at(a, 52), a))
                if not code or not any(x[2] == "ret" for x in code[:10]):
                    continue
                if not any(x[2] in ("comiss", "ucomiss") for x in code[:6]):
                    continue
                found[a] = code
    with (
        (WORK / "review/ki-leaves.txt").open("w", encoding="utf8") as stream,
        redirect_stdout(stream),
    ):
        for a, code in sorted(found.items()):
            print(hex(a), "owner", hex(im.fnat(a) or 0), "pre", im.at(a - 12, 12).hex())
            for addr, size, mn, op in code:
                print(hex(addr), mn, op)
                if mn == "ret":
                    break
    print(len(found))


if __name__ == "__main__":
    main()
