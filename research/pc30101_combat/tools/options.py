"""Locate keyed float coefficient domains without inferring a union from row size alone."""

from collections import Counter, defaultdict

from lab import MAGIC, Archive, Image, f32, hits, i32, p32, u32
from machine import fl

LOOK = {
    0xFE0A,
    0x254F,
    0x4108,
    0x70FA,
    0xD0DE,
    0xAB6B,
    0xFFE9,
    0xBD9F,
    0x74F,
    0x6331,
    0xB4FE,
    0xB6EC,
    0x2D09,
    0xBCCC,
    0xB98F,
}


def targets(g, start):
    window = []
    all_keys = defaultdict(list)
    for ins in g.dis(start):
        if ins.mnemonic == "call" and ins.op_str in ("0x6172ac", "0x6172d4"):
            for m in reversed(window[-7:]):
                if m.mnemonic == "mov" and m.op_str.startswith("edx, 0x"):
                    all_keys[int(m.op_str.split(", ")[1], 16)].append(ins.address)
                    break
                if m.mnemonic == "call" and m.op_str != "0x19a780":
                    break
        window.append(ins)
    return all_keys


def main():
    ar = Archive()
    g = Image()
    kk = targets(g, 0x69A814)
    print("Main", len(kk), sum(map(len, kk.values())))
    query = LOOK | set(kk)
    owners = defaultdict(list)
    counts = Counter()
    for i, b in enumerate(ar.members):
        if not b.startswith(MAGIC) or len(b) < 9:
            continue
        n = u32(b, 4)
        if n and len(b) >= 8 + n * 32:
            rr = [b[8 + 32 * j : 40 + 32 * j] for j in range(n)]
            cover = {u32(r, 20) for r in rr} & query
            if cover:
                valid = sum(1 for r in rr if 0 <= f32(r, 24) <= 10000 and u32(r, 20) < 65536)
                print(
                    "grid",
                    i,
                    n,
                    len(b) - 8 - 32 * n,
                    len(cover),
                    valid,
                    "look",
                    [
                        (hex(u32(r, 20)), round(fl(i32(r, 16) * f32(r, 24)), 6))
                        for r in rr
                        if u32(r, 20) in LOOK
                    ][:18],
                )
                for k in cover:
                    owners[k].append(i)
    for k in sorted(LOOK - owners.keys()):
        seen = []
        for i, b in enumerate(ar.members):
            if not b.startswith(MAGIC):
                continue
            n = u32(b, 4)
            if n and len(b) > 8 and (len(b) - 8) % n == 0:
                step = (len(b) - 8) // n
                for off in hits(b, p32(k)):
                    if off >= 8 and (off - 8) % step % 2 == 0:
                        seen.append((i, step, (off - 8) % step))
        counts.update(seen)
        print("missing", hex(k), seen[:10])
    print(
        "unplaced MAIN",
        len(kk.keys() - owners.keys()),
        [hex(a) for a in sorted(kk.keys() - owners.keys())][:34],
        "frequent",
        counts.most_common(10),
    )


if __name__ == "__main__":
    main()
