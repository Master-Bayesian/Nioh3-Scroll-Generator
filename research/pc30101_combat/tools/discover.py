"""Bounded discovery queries. Emit only structure and small diagnostic excerpts."""

import struct

from explore import texts
from lab import MAGIC, Archive, Image, f32, u16, u32

ar = Archive()
msg = Archive(17)
g = Image()
ids = {0x312, 0x9F, 0x17D, 0x6F, 0x2BF, 0x86, 0x6D}
for i, b in enumerate(ar.members):
    if not b.startswith(MAGIC):
        continue
    n = u32(b, 4)
    if not 140 < n < 1800 or len(b) - 8 < n * 12:
        continue
    step = (len(b) - 8) // n
    for width in set((28, step)):
        if width > 512 or len(b) - 8 < width * n:
            continue
        for off in range(0, width - 1, 2):
            keys = [u16(b, 8 + off + j * width) for j in range(n)]
            if len(ids.intersection(keys)) >= 6 and len(set(keys)) > n * 0.62:
                print(
                    "candidate",
                    i,
                    n,
                    width,
                    off,
                    "unique",
                    len(set(keys)),
                    "max",
                    max(keys),
                    "row indexes",
                    {hex(k): keys.index(k) for k in ids if k in keys},
                    "end",
                    len(b) - 8 - width * n,
                )
                if width == 28:
                    for k in sorted(ids):
                        if k in keys:
                            j = 8 + keys.index(k) * width
                            print(hex(k), b[j : j + width].hex(" ", 4))
for m in [140, 543, 571, 70, 597]:
    d = dict(texts(msg[m]))
    print(m, len(d), [d.get(i) for i in [0x252A67A, 0x373F974]])
for j, b in enumerate(ar.rows(329)):
    if u16(b, 12) in [0xF2CA, 0xE890, 0x8A17, 0x62C5, 0xAF2C, 236, 23758, 0x38BA, 0x4FEB, 0xE9B1]:
        print("group", j, hex(u16(b, 12)), hex(u32(b, 44)), u32(b, 4), b[80])
for k in [0xB554, 0xDD41, 0xEF, 0x882C, 0x4058, 0x3464, 0xB6EC, 0x2D09, 0x7982, 0xD6A4, 0xA784]:
    rows = [
        (
            struct.unpack_from("<i", x, 4)[0],
            u16(x, 82),
            round(f32(x, 8), 4),
            round(f32(x, 8 + (u16(x, 82) - 1) * 4), 4),
        )
        for x in ar.rows(1333)
        if u16(x, 80) == k
    ]
    if rows:
        print(hex(k), rows[:15], len(rows))
    vals = [
        (struct.unpack_from("<i", x, 0)[0], round(f32(x, 4), 5), x[10])
        for x in ar.rows(228)
        if u16(x, 8) == k
    ]
    if vals:
        print(hex(k), vals[:21], len(vals))
for a in [0x69A814, 0x9312A8]:
    print(hex(a), hex(g.fn[a]))
