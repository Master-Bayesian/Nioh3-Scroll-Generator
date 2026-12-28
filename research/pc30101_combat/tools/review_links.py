"""Generate bounded, private instruction and table indices for cross-review."""

from contextlib import redirect_stdout

from curves import by_key
from lab import WORK, Archive, Image, f32, p32, u32
from resources import OPTION_SHARDS


def direct(vm, addr):
    return int.from_bytes(vm.at(addr, 8), "little") - 0x7FF608570000


def main():
    im = Image()
    ar = Archive()
    out = WORK / "review"
    out.mkdir(exist_ok=True)
    with (out / "tools.txt").open("w", encoding="utf8") as f, redirect_stdout(f):
        for j, b in enumerate(ar.rows(414)):
            print("414", j, b.hex(" ", 4))
        for ordx in (758, 782):
            for j, b in enumerate(ar.rows(ordx)):
                if any(p32(k) in b for k in (454728, 782823, 20012, 20013, 34038)):
                    print(ordx, j, b.hex(" ", 4))
        for key in (0x90C5, 0x9663, 0x62B, 0xC5C9):
            for typ in (False, True):
                pts = by_key(ar, typ).get(key)
                if pts:
                    print(1333 if typ else 228, hex(key), pts)
        for n in OPTION_SHARDS:
            for j, b in enumerate(ar.rows(n)):
                if u32(b, 20) in (0x690D, 0x6F83):
                    print(n, j, hex(u32(b, 20)), f32(b, 16), f32(b, 24), b.hex(" ", 4))
    refs = im.refs((0xAE5580, 0x6F9C20, 0x2306350, 0x23095DC))
    with (out / "fists.txt").open("w", encoding="utf8") as f, redirect_stdout(f):
        for table in (0x3DCCCC0, 0x3DC9AC8):
            for off in range(0, 0x110, 8):
                print(hex(table), hex(off), hex(direct(im, table + off)))
        for dest, ls in refs.items():
            print(hex(dest), len(ls))
            for a in ls:
                b = im.fnat(a)
                if not b:
                    continue
                if dest == 0x6F9C20 and not any(
                    bytes([x]) in im.at(a - 88, 88) for x in (0x8A, 0xB0)
                ):
                    continue
                print(hex(dest), hex(b), hex(a))
                if im.fn[b] - b < 0x10000:
                    for k in im.dis(b, min(a + 28, im.fn[b])):
                        if k.address >= a - 80:
                            print(hex(k.address), k.mnemonic, k.op_str)
    for name, ls in [
        ("placement", [0x3788, 0x378C, 0x3790, 0x3794, 0x3798, 0x379C, 0x138]),
        ("motion-keys", [0x1460, 0x1462, 0x1464, 0x1466]),
        ("stack-reader", [0x944]),
    ]:
        with (out / (name + ".txt")).open("w", encoding="utf8") as f, redirect_stdout(f):
            for off in ls:
                for a in im.find(p32(off)):
                    entry = im.fnat(a)
                    if not entry or a - entry > 0x10000:
                        continue
                    if off == 0x138 and b"\x69" not in im.at(a - 3, 3):
                        continue
                    for k in im.dis(entry, min(a + 10, im.fn[entry])):
                        if k.address <= a < k.address + k.size and hex(off) in k.op_str:
                            if off == 0x138 and k.mnemonic != "imul":
                                continue
                            print(hex(off), hex(entry), hex(k.address), k.mnemonic, k.op_str)
                            break
    print("private indices ready")


if __name__ == "__main__":
    main()
