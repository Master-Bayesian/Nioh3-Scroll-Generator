import json
import struct
from collections import Counter

from lab import OLD, Archive, u16, u32

wm = OLD / "event-graph-20261111"


def sections(data):
    return [struct.unpack_from("<II", data, 4 + 8 * i) for i in range(16)]


if __name__ == "__main__":
    bank = Archive(1)
    print("names", bank.order[6880:6988])
    tab = Archive(8)[0]
    print("dict", len(tab), tab[:96].hex(" ", 4), tab[u32(tab, 60) : u32(tab, 60) + 67])
    print("lfmo 000", bank.order[40:76].hex(" ", 4))
    action = [
        (i, b, sections(b))
        for i, b in enumerate(bank.members)
        if len(b) > 132 and u32(b) == 16 and u32(b, 4) == 132
    ]
    counts = Counter(
        (s[1][1] // max(1, u16(b, 136)), s[2][1] % 192, s[5][1] % 208, s[7][1] % 336)
        for i, b, s in action
    )
    print(len(action), counts)
    for key, rec in json.loads((wm / "WEAPON_RESOURCE_MANIFEST.json").read_bytes())[
        "resources"
    ].items():
        name = rec[0]["name"].encode()
        j = bank.order.find(name)
        matches = [i for i in range(570) if u32(bank.order, 40 + i * 12 + 8) in (j, j - 6888)]
        print(
            key, j, matches, [len(bank[i]) for i in matches], [u16(bank[i], 136) for i in matches]
        )
    print("sample", [(i, len(b), u16(b, 136), s[1:3]) for i, b, s in action[:5]])
    print("dict 2", tab[:24], tab[60:69])
