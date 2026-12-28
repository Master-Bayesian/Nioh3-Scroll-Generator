"""Join archive_17 localized labels to typed ordinals. A missing key stays missing."""

from functools import lru_cache

from explore import texts
from lab import Archive, check, u16, u32

BUNDLES = {
    "zh": (571, 866, 504, 611, 25, 256, 177, 297, 644, 861, 441),
    "en": (70, 882, 757, 893, 677, 736, 30, 723, 218, 439, 144),
}


@lru_cache(maxsize=1)
def labels():
    ar = Archive(17)
    return {
        lang: {k: v for n in bundle for k, v in texts(ar[n])} for lang, bundle in BUNDLES.items()
    }


def skills(ar, rels):
    rows = {u16(b): b for b in ar.rows(1094, 148, 1191)}
    check(len(rows) == 1191, "duplicate skill labels")
    check(set(rows) == set(rels), "mismatched skill index")
    result = {}
    for lang, msg in labels().items():
        direct = {k: msg[u32(r, 12)] for k, r in rows.items() if msg.get(u32(r, 12))}
        names = direct.copy()
        for k, r in rows.items():
            if u32(r, 12):
                continue
            parent = direct.get(u16(rels[k], 0x24))
            mod = msg.get(u32(r, 0x28))
            if parent and mod and msg.get(u32(r, 0x2C)):
                names[k] = f"{parent} ({mod})" if lang == "en" else f"{parent}（{mod}）"
        result[lang] = names
    return result
