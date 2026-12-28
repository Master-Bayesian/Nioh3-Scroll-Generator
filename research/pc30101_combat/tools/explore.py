"""Private, read-only query console for selected captured sections and game data."""

import re
import sys
import traceback

from lab import (
    MAGIC,
    WORK,
    Archive,
    Image,
    check,
    hits,
    p32,
    u16,
    u32,
)

images = {}
archives = {}


def image(version="3110"):
    if version not in images:
        images[version] = Image(version)
    return images[version]


def arc(n=3):
    if n not in archives:
        archives[n] = Archive(n)
    return archives[n]


def texts(data):
    pos = 0
    while pos < len(data):
        key, n = u32(data, pos), u32(data, pos + 4)
        end = pos + 8 + 2 * n
        check(1 <= n <= 32768 and end <= len(data) and u16(data, end - 2) == 0, "message layout")
        yield key, data[pos + 8 : end - 2].decode("utf-16-le")
        pos = end


def report(g, source, target):
    anchor = source.fnat(target)
    if anchor is None:
        anchor = target
    near = max(anchor, target)
    buf = source.at(near, 160)
    pattern = bytearray(buf)
    ignored = set()
    for x in source.dis(near, near + 160):
        if x.mnemonic in ("call", "jmp") or x.mnemonic.startswith("j"):
            off, n = x.imm_offset, x.imm_size
        elif "rip" in x.op_str:
            off, n = x.disp_offset, x.disp_size
        else:
            continue
        start = x.address - near + off
        ignored.update(range(start, start + n))
    for j in (94, 52, 30, 20, 12):
        seq = b"".join(
            b"." if k in ignored else re.escape(bytes([b])) for k, b in enumerate(pattern[:j])
        )
        res = [x.start() + g.lo for x in re.finditer(seq, g.text, re.S)]
        if res:
            print(
                f"{target:x} len={j} matches={len(res)}",
                [f"{a:x}@{g.fnat(a) or 0:x}" for a in res[:6]],
            )
            return
    print(f"{target:x} no match")


def query(args):
    cmd, *args = args
    if cmd == "match":
        ver, *args = args
        for a in args:
            report(image(), image(ver), int(a, 16))
    elif cmd in ("map", "dis", "refs", "hex", "find", "grep", "calls"):
        ver, *args = args
        g = image(ver)
        if cmd == "refs":
            for k, v in g.refs([int(x, 16) for x in args]).items():
                print(hex(k), len(v), [f"{a:x}/{g.fnat(a) or 0:x}" for a in v][:80])
            return
        if cmd == "find":
            for tok in args:
                match = g.find(bytes.fromhex(tok))
                print(tok, len(match), [f"{a:x}/{g.fnat(a) or 0:x}" for a in match[:38]])
            return
        if cmd in ("grep", "calls"):
            for source in args[0].split(","):
                a = int(source, 16)
                for x in g.dis(a):
                    if cmd == "grep" and re.search(args[1], f"{x.mnemonic} {x.op_str}"):
                        print(f"{x.address:x} {x.mnemonic} {x.op_str}")
                    if cmd == "calls" and x.mnemonic == "call":
                        print(f"{x.address:x}:{x.op_str}", end=" ")
                print()
            return
        for pair in args:
            a, *sizes = [int(s, 16) for s in pair.split("+")]
            start = g.fnat(a)
            print(f"{a:x} {start or 0:x}..{g.fn.get(start, 0):x}")
            if cmd == "hex":
                print(g.at(a, sizes[0] if sizes else 64).hex(" ", 4))
            if cmd == "dis":
                g.view(a, a + sizes[0] if sizes else g.fn[start])
    elif cmd in ("ar", "rows", "keys", "pattern", "shape"):
        r = arc()
        for spec in args:
            if cmd == "pattern":
                tok = bytes.fromhex(spec)
                for i, data in enumerate(r.members):
                    ids = hits(data, tok)
                    if ids:
                        n = u32(data, 4) if data.startswith(MAGIC) else 0
                        w = (len(data) - 8) // n if n and (len(data) - 8) % n == 0 else None
                        print(i, n, w, len(ids), [divmod(j - 8, w) if w else j for j in ids[:6]])
                continue
            index, *values = [int(s, 0) for s in spec.split("/")]
            data = r[index]
            print(index, len(data), u32(data, 4) if len(data) >= 8 else "-")
            if cmd == "ar":
                k = values[0] if values else 0
                print(data[k : k + (values[1] if len(values) > 1 else 112)].hex(" ", 4))
            elif cmd == "keys":
                rows = r.rows(index)
                for j, row in enumerate(rows):
                    if u16(row, values[0]) in values[1:]:
                        print(j, row.hex(" ", 4))
            elif cmd == "shape":
                print(len(r.rows(index)[0]))
            else:
                rows = r.rows(index)
                print("stride", len(rows[0]))
                for j in values or [0]:
                    print(j, rows[j].hex(" ", 4))
    elif cmd in ("text", "label"):
        for i, data in enumerate(arc(17).members):
            if cmd == "text" and not any(x.encode("utf-16-le") in data for x in args):
                continue
            if cmd == "label" and not any(p32(int(x, 16)) in data for x in args):
                continue
            for k, t in texts(data):
                if (
                    cmd == "text" and (t in args or (len(t) < 60 and any(x in t for x in args)))
                ) or (cmd == "label" and k in [int(x, 16) for x in args]):
                    print(i, hex(k), t[:64])
    elif cmd == "rea":
        folder, name, *patterns = args
        check(re.fullmatch("rea[0-9]+", folder) and re.fullmatch("[a-f0-9]+", name), "path")
        lines = (WORK / folder / (name + ".c")).read_text("utf-8").splitlines()
        for n, line in enumerate(lines):
            if not patterns or any(re.search(p, line) for p in patterns):
                print(n + 1, line[:190])
    else:
        raise ValueError(cmd)


if __name__ == "__main__":
    if len(sys.argv) > 1:
        query(sys.argv[1:])
    else:
        image()
        arc()
        print("READY", flush=True)
        for line in sys.stdin:
            if line.strip() == "exit":
                break
            try:
                for s in line.strip().split(";"):
                    query(s.split())
            except Exception:
                traceback.print_exc()
            print("END", flush=True)
