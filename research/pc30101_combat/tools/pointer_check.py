"""Infer the retained pointer base independently of PE analysis coordinates."""

import struct
from collections import Counter, defaultdict

from lab import Image, digest, write

g = Image()
base, raw = g.sections[".rdata"]
addresses = [
    (base + i * 8, n)
    for i, (n,) in enumerate(struct.iter_unpack("<Q", raw))
    if 0x7FF000000000 < n < 0x800000000000
]
buckets = defaultdict(list)
for k in g.keys:
    buckets[k & 65535].append(k)
weights = Counter()
for n in set(n for _, n in addresses):
    for k in buckets[n & 65535]:
        weights[n - k] += 1


def aligned(value):
    return g.lo <= value < g.hi


def markers(candidate):
    num = sum(n - candidate in g.fn for _, n in addresses)
    vals = {p: n - candidate for p, n in addresses if aligned(n - candidate)}
    consecutive = sum(v in g.fn and vals.get(p + 8) in g.fn for p, v in vals.items())
    return dict(
        base=hex(candidate),
        distinct_starts=weights[candidate],
        pointer_hits=num,
        adjacent_pairs=consecutive,
        aligned_targets=len(vals),
    )


candidates = [k for k, _ in weights.most_common(5)]
if g.base not in candidates:
    candidates.append(g.base)
ranking = [markers(k) for k in candidates]
for r in ranking:
    print(r)
retained = candidates[0]
details = {}
for vt in [0x3DD2608, 0x3DCC220]:
    absolute = struct.unpack("<Q", g.at(vt + 0x78, 8))[0]
    table = [hex(n - retained) for (n,) in struct.iter_unpack("<Q", g.at(vt, 0x98))]
    print(hex(vt), table)
    a = absolute - retained
    print(hex(a), hex(g.fnat(a) or 0))
    if aligned(a):
        g.view(a, min(g.fn.get(a, a + 0x40), a + 0x3C))
    details[hex(vt)] = dict(
        address_slot=hex(vt + 0x78),
        target=hex(a),
        entry=g.fnat(a) == a,
        first_bytes_sha256=digest(g.at(a, 8)),
    )
write(
    "pointer-check.json",
    dict(
        declared_analysis_base=hex(g.base),
        pointer_base=hex(retained),
        all_candidates_scored=len(weights),
        sample=len(addresses),
        rankings=ranking,
        slots=details,
    ),
)
