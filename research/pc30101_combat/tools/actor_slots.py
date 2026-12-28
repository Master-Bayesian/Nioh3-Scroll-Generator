"""Identify the agent virtual table used by the attack packet fixture."""

import re

from lab import Image, check, i32, write
from machine import q
from status_factory import PT

TABLE = 0x3C14CB8


def lookup(im):
    lo, data = im.sections[".rdata"]
    matches = [lo + m.start() for m in re.finditer(re.escape(q(PT + 0x32F444)), data)]
    check(matches == [TABLE + 0xC0], "isolated reference")
    check(im.at(TABLE + 0x178, 8) == q(PT + 0x31AD90), "tag getter virtual")
    refs = []
    for m in re.finditer(rb"[\x48\x4c]\x8d[\x05\x0d\x15\x1d\x25\x2d\x35\x3d]", im.text):
        p = m.start()
        dest = im.lo + p + 7 + i32(im.text, p + 3)
        if abs(dest - TABLE) < 0x100:
            refs.append([hex(dest), hex(im.lo + p), hex(im.fnat(im.lo + p) or 0)])
    return dict(
        table=hex(TABLE), getters={"0xc0": "0x32f444", "0x178": "0x31ad90"}, references=refs
    )


if __name__ == "__main__":
    r = lookup(Image())
    print(r["references"][:24])
    write("agent-slots.json", r)
