"""Cross-reference mission threshold readers for bounded local review."""

from contextlib import redirect_stdout

from lab import WORK, Image


def main():
    g = Image()
    dsts = (0x5AF054, 0x6F60A8, 0x5878B8)
    out = WORK / "review"
    out.mkdir(exist_ok=True)
    with (out / "levels.txt").open("w", encoding="utf8") as f, redirect_stdout(f):
        for a, ls in g.refs(dsts).items():
            print(hex(a), len(ls))
            for x in ls:
                print(hex(a), hex(x), hex(g.fnat(x) or 0))
        for off in (0x174, 0x176, 0x17C):
            for x in g.find(off.to_bytes(4, "little")):
                b = g.fnat(x)
                if not b or b > x - 4:
                    continue
                if not any(z in g.at(x - 4, 4) for z in (0xB7, 0xBF, 0x8D)):
                    continue
                for k in g.dis(b, min(g.fn[b], x + 9)):
                    if (
                        hex(off) in k.op_str
                        and k.address <= x < k.address + k.size
                        and k.mnemonic in ("movzx", "movsx", "lea")
                    ):
                        print(hex(off), hex(b), hex(k.address), k.mnemonic, k.op_str)
                        break
    with (out / "leaf.txt").open("w", encoding="utf8") as f, redirect_stdout(f):
        for a, ls in g.refs((0x6F9C20, 0x9D3E7C, 0xA4EA10, 0x23095DC, 0xAE5580, 0x2306350)).items():
            for x in ls:
                if g.fnat(x) is None:
                    print(hex(a), hex(x), g.at(x - 24, 40).hex(" "))
        for x in g.find(b"\x44\x09\x00\x00"):
            if g.fnat(x) is None:
                print("0x944", hex(x), g.at(x - 12, 24).hex(" "))
    print("private reader list complete")


if __name__ == "__main__":
    main()
