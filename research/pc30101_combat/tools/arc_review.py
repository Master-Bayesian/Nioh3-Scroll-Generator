"""Small read-only tables and explicit instruction windows for mechanics review."""

import sys
from contextlib import redirect_stdout

from lab import WORK, Archive, Image, f32, u16, u32


def main():
    g = Image()
    ar = Archive()
    out = WORK / "review"
    for arg in sys.argv[1:]:
        cmd, *data = arg.split("/")
        if cmd == "dwords":
            for item in data:
                v, size = (int(k, 16) for k in item.split("+"))
                with (out / ("dwords-" + item + ".txt")).open("w", encoding="utf8") as f:
                    for k in range(0, size, 4):
                        print(hex(k // 4), hex(v + k), hex(u32(g.at(v + k, 4))), file=f)
        elif cmd == "table":
            for item in data:
                v, size = (int(k, 16) for k in item.split("+"))
                with (
                    (out / ("table-" + item + ".txt")).open("w", encoding="utf8") as f,
                    redirect_stdout(f),
                ):
                    for k in range(0, size, 8):
                        target = int.from_bytes(g.at(v + k, 8), "little") - 0x7FF608570000
                        if 0 < target < g.hi:
                            print(hex(k), hex(target), hex(g.fnat(target) or 0))
        elif cmd == "span":
            for item in data:
                left, size = (int(v, 16) for v in item.split("+"))
                with (
                    (out / ("span-" + item + ".txt")).open("w", encoding="utf8") as f,
                    redirect_stdout(f),
                ):
                    g.view(left, left + size)
        elif cmd == "sizes":
            for token in data:
                size = int(token)
                for i in range(len(ar.members)):
                    b = ar[i]
                    if len(b) < 8:
                        continue
                    if len(b) - 8 == u32(b, 4) * size and len(b) > 8:
                        rows = ar.rows(i, size)
                        r = [u16(x, 88) for x in rows] if size >= 90 else []
                        print(
                            size,
                            i,
                            len(rows),
                            r[:3],
                            r[-3:],
                            bool(r and all(a < b for a, b in zip(r, r[1:]))),
                            [round(f32(rows[0], k), 3) for k in range(28, 48, 4)]
                            if size >= 48
                            else [],
                        )
        elif cmd == "fields":
            key = int(data[0], 16)
            field = data[1]
            span = int(data[2], 16)
            selected = []
            with (
                (out / f"references-{key:x}-{field}.txt").open("w", encoding="utf8") as f,
                redirect_stdout(f),
            ):
                for a in g.refs([key]).get(key, []):
                    fn = g.fnat(a)
                    if fn is None:
                        continue
                    for x in g.dis(a + 5, min(a + 5 + span, g.fn[fn])):
                        if f"+ 0x{field}]" in x.op_str and "dword ptr [" in x.op_str:
                            print(hex(fn), hex(a), hex(x.address), x.mnemonic, x.op_str)
                            selected.append(hex(fn))
            print("matches", len(selected), len(set(selected)), list(dict.fromkeys(selected))[:18])
        elif cmd == "view":
            for k in data:
                a = int(k, 16)
                owner = g.fnat(a)
                print(k, hex(owner or 0), hex(g.fn.get(owner, 0)))
        elif cmd == "fieldrow":
            for token in data:
                a, b = map(int, token.split("-"))
                if a == 1155:
                    from targets import rows

                    row = rows(ar)[b]
                else:
                    row = ar.rows(a)[b]
                with (out / f"{a}-{b}.txt").open("w", encoding="utf8") as f:
                    for at in range(0, len(row), 16):
                        print(f"{at:03x}", row[at : at + 16].hex(" "), file=f)
        elif cmd == "rows":
            k = int(data[0])
            rr = ar.rows(k)
            print(k, len(rr), len(rr[0]))
            for i in data[1:]:
                z = rr[int(i)]
                print(i, z[:44].hex(" "), z[-12:].hex(" "))
        else:
            raise ValueError(cmd)


if __name__ == "__main__":
    main()
