"""Read-only DLC2 parameter and section checks. No native image is loaded for execution."""

import bisect
import collections
import hashlib
import json
import os
import re
import struct
import sys
import zlib
from pathlib import Path

import capstone
import pefile

WORK = Path(os.environ["DLC2_RESEARCH"])
ORIG = Path(os.environ["DLC2_ARCHIVE"])
GAME = Path(os.environ["DLC2_GAMEROOT"])
WC = Path(os.environ["DLC2_WC"])
OP = Path(os.environ["DLC2_OP"])
RECORDS = WORK / "records"
HERE = Path(__file__).resolve().parent.parent
ARCH = Path(os.environ["DLC2_ARCH"])
OLD = Path(os.environ["DLC2_OLD"])
CARRIER = ORIG / "carrier/pc3110-research-only.dll"
PINS = {
    "3110": (CARRIER, "921f53be63ee82f34acc8c32c8170b18b05df07df533f3c507c623b02f323cfc"),
    "3001": (
        ARCH / "dlc2-pc30001-port-20261216/private/carrier/pc30001-research-only.dll",
        "badf50df5ebd5f470dc85dd7544aecb92f116733e3c15d2d837c8f5fa71c4aa9",
    ),
    "202": (
        OLD / "r16-native-buffs-20261019/rea/carrier-01/Nioh3_pc202_postloader.buff-analysis.dll",
        "cda860c622303af8ed20d903830ad9a2beb935cb98233c995b4a4d2fd297046f",
    ),
}
EXE = "0c72e515813d2da37f52497d124803a3172e9d3b2829075795505c81c40a5f06"
APINS = {
    14: (
        "ab5fd8148fb543a845ac37138bec9cf7fd8c9f09a039d8cbdf8ba8f41d8948e1",
        "2321077b71abfabfc787e6c4aec73db29ddd89848349cd81498d440ed9487c38",
        "6c1f28b56de89ef21ddae636ef975437ec7ca05bd596831b31ebfbc2432c17c2",
    ),
    0: (
        "b583151ff6b4de0433371db2481c2553412ff246ccf013ef5d91355a6158bd01",
        "893d471844c837159810f8b161f3b56b34df2a017a1d1f57852e8ff27214a7e5",
        "b8425a3849c35c5e8b9bf7c6f7b1436eef0d17e7c82efab2f62558a6207fe80e",
    ),
    1: (
        "8c731d1113ea6edbcf836b92da002667a55b06408b37688e1fcb29e623779b18",
        "3c9e3d3bc7fcd5787d923f60b3d7004c228a73d3b4cf2ecead8db47495d001ff",
        "159cdf9ae7eaf7b26078c6dbbec54b2059f8c1319f65bf797e46c96ecc111b85",
    ),
    3: (
        "c9c76f71409505b42cc5df4f35821458509045c4c59ed9fb8784f3643262c884",
        "ddbeaeda1b566d751a3745bad1a25ce82d339ab8b8469b43300f22fe05a0731c",
        "bd79ceb95ad765e9a507868e8f266d6cbad78a02247b53eb128e28add5f1be73",
    ),
    8: (
        "d0a408cdc60a653085219035f8704b012d4dc000d43809d4aa7e0dd5f1dd8a1b",
        "75284005ba1e903d1119775a51c2307c6e484ffddc37731a12699231c369bef6",
        "7279c14ad2cd8ec89c2078fc7f0984588703b2ff8d6a8d0b938d8936261f2e23",
    ),
    17: (
        "273712ddc4f20d3bc14dac830fbdf4764d0af8c68e851e82412e92d6d11b1b1c",
        "a37305a14de2b507d271310788f509d545b0cc87d62100d50de30c3796bf0252",
        "940a19efefbdb0a340a05b43d74ffd148b9852c84c5d4a220d929a45998d154e",
    ),
}
MAGIC = b"\x00\x22\x04\x20"


def check(test, message):
    if not test:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def read(path, pin):
    data = path.read_bytes()
    check(digest(data) == pin, f"Input changed: {path.name} {digest(data)}")
    return data


def write(name, value):
    target = RECORDS / name
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(
        json.dumps(value, indent=2, ensure_ascii=False, allow_nan=False) + "\n",
        encoding="utf-8",
        newline="\n",
    )


def u16(b, i=0):
    return struct.unpack_from("<H", b, i)[0]


def u32(b, i=0):
    return struct.unpack_from("<I", b, i)[0]


def i32(b, i=0):
    return struct.unpack_from("<i", b, i)[0]


def f32(b, i=0):
    return struct.unpack_from("<f", b, i)[0]


def p16(k):
    return struct.pack("<H", k)


def p32(k):
    return struct.pack("<I", k)


def hits(b, tok):
    return [x.start() for x in re.finditer(re.escape(tok), b)]


def inflate(raw, length):
    check(length <= 4194304, "member extent")
    at, result = 0, bytearray()
    while len(result) < length:
        d = u32(raw, at)
        size = d & 32767
        end = at + 4 + size
        check(0 < size and d <= 65535 and end <= len(raw), "chunk extent")
        buf = raw[at + 4 : end]
        limit = min(16384, length - len(result))
        if d & 32768:
            dc = zlib.decompressobj()
            buf = dc.decompress(buf, limit + 1)
            check(dc.eof and not dc.unused_data and not dc.unconsumed_tail, "stream end")
        check(0 < len(buf) <= limit, "chunk length")
        result.extend(buf)
        at = (end + 15) & ~15
        check(not any(raw[end:at]), "padding")
    check(len(raw) - at <= 15 and not any(raw[at:]), "trailing data")
    return bytes(result)


class Archive:
    def __init__(self, number=3):
        total = {0: 15, 1: 570, 3: 1534, 8: 1, 14: 357, 17: 920}[number]
        self.number = number
        names = ("archive", "lfm_order", "load_inf")
        self.pins = dict(zip(names, APINS[number]))
        data, order, index = [
            read(GAME / f"archive/{k}_{number:02d}.bin", v) for k, v in self.pins.items()
        ]
        check(
            struct.unpack_from("<4sIQQQ", data) == (b"LFMB", 0, total, len(data), 4096),
            "archive header",
        )
        check(
            struct.unpack_from("<4sII4xII", order) == (b"LFMO", 1, total, 40, 40 + total * 12)
            and u32(index) == total
            and len(index) == 4 + 12 * total,
            "archive index",
        )
        self.members = []
        self.order = order
        last = 32 + total * 32
        for i in range(total):
            pos, n, size, codec = struct.unpack_from("<QQQQ", data, 32 + 32 * i)
            check(
                pos >= last
                and pos % 4096 == 0
                and pos + size <= len(data)
                and n <= 4194304
                and (codec == 1 or (codec == 0 and n == size)),
                f"entry {i}",
            )
            check(
                u32(order, 44 + i * 12) == i
                and struct.unpack_from("<III", index, 4 + i * 12) == (i, n, codec),
                f"entry companions {i}",
            )
            last = pos + size
            raw = data[pos:last]
            self.members.append(inflate(raw, n) if codec else raw)

    def __getitem__(self, n):
        return self.members[n]

    def rows(self, i, size=None, count=None):
        b = self[i]
        n = u32(b, 4)
        check(b.startswith(MAGIC) and n and not (len(b) - 8) % n, f"fixed rows {i} {b[:8].hex()}")
        stride = (len(b) - 8) // n
        check(
            (size is None or stride == size) and (count is None or count == n),
            f"shape {i} {n} x {stride}",
        )
        return [b[j : j + stride] for j in range(8, len(b), stride)]

    def summary(self):
        def member(i, data):
            n = u32(data, 4) if data.startswith(MAGIC) and len(data) >= 8 else None
            stride = (len(data) - 8) // n if n and (len(data) - 8) % n == 0 else None
            return [i, len(data), digest(data), n, stride]

        return dict(
            pins=self.pins,
            columns=[
                "ordinal",
                "decoded_bytes",
                "sha256",
                "standard_header_count",
                "inferred_fixed_stride",
            ],
            members=[member(i, b) for i, b in enumerate(self.members)],
        )


class Image:
    """A byte view over a pinned, non-executable offline capture."""

    def __init__(self, version="3110"):
        self.version = version
        raw = read(*PINS[version])
        pe = pefile.PE(data=raw, fast_load=True)
        self.base = pe.OPTIONAL_HEADER.ImageBase
        self.sections = {
            s.Name.rstrip(b"\0").decode(): (
                s.VirtualAddress,
                raw[s.PointerToRawData : s.PointerToRawData + s.SizeOfRawData],
            )
            for s in pe.sections
            if s.SizeOfRawData
        }
        self.lo, self.text = self.sections[".text"]
        self.hi = self.lo + len(self.text)
        pdata = self.sections[".pdata"][1]
        self.fn = {
            start: end
            for start, end, _ in struct.iter_unpack("<III", pdata[: len(pdata) // 12 * 12])
            if self.lo <= start < end <= self.hi
        }
        self.keys = sorted(self.fn)
        self.idx = {a: i for i, a in enumerate(self.keys)}
        self.lengths = [self.fn[a] - a for a in self.keys]
        self.md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        self.md.detail = True
        self.sections_info = {}
        if version == "3110":
            man = json.loads((ORIG / "sections/manifest.json").read_bytes())
            check(
                man["file_version_text"] == "3.1.1.0"
                and man["from_private_carrier"] == PINS[version][1]
                and self.base == int((ORIG / "base").read_text()),
                "manifest binding",
            )
            for r in man["sections"]:
                name = r["name"]
                addr, block = self.sections[name]
                expected = read(ORIG / "sections" / r["filename"], r["sha256"].lower())
                check(addr == int(r["rva"], 0) and block == expected, name)
                self.sections_info[name] = dict(
                    rva=hex(addr), bytes=len(block), sha256=digest(block)
                )

    def at(self, a, n):
        for lo, block in self.sections.values():
            if lo <= a and a + n <= lo + len(block):
                return block[a - lo : a - lo + n]
        raise ValueError(f"unmapped {a:x}:{n}")

    def fnat(self, addr):
        a = self.keys[bisect.bisect_right(self.keys, addr) - 1]
        return a if a <= addr < self.fn[a] else None

    def dis(self, a, end=None):
        if end is None:
            end = self.fn[self.fnat(a)]
        return self.md.disasm(self.at(a, end - a), a)

    def view(self, a, end):
        for x in self.dis(a, end):
            suffix = ""
            for o in x.operands:
                if o.type == capstone.CS_OP_MEM and o.mem.base == capstone.x86.X86_REG_RIP:
                    p = x.address + x.size + x.disp
                    suffix = f"  ; [{p:x}]"
                    if 0x3B00000 < p < 0x4800000:
                        try:
                            suffix += f" {f32(self.at(p, 4)):.9g}"
                        except ValueError:
                            pass
            print(f"{x.address:08x} {x.mnemonic:10} {x.op_str}{suffix}")

    def find(self, x):
        return [self.lo + pos for pos in hits(self.text, x)]

    def refs(self, targets):
        out = collections.defaultdict(list)
        targets = set(targets)
        for m in re.finditer(b"[\xe8\xe9]", self.text[:-4]):
            a = m.start() + self.lo
            dst = a + 5 + i32(self.text, m.start() + 1)
            if dst in targets:
                out[dst].append(a)
        return out


def survey():
    image = Image()
    profile = json.loads((WC / "data/game_versions/pc_v3_01_01.json").read_bytes())
    check(
        EXE == profile["provenance"]["executable_sha256"].lower()
        and profile["file_version"] == [3, 1, 1, 0],
        "profile",
    )
    exe = read(GAME / "Nioh3.exe", EXE)
    sites = {}
    for name, row in profile["text_sites"].items():
        addr = int(row["rva"], 0)
        sig = bytes.fromhex(row["captured_signature"])
        check(image.at(addr, len(sig)) == sig and len(sig) == row["signature_size"], name)
        sites[name] = [hex(addr), len(sig), digest(sig)]
    check(len(sites) == 22, "anchor count")
    binding = dict(
        build="3.1.1.0",
        steam_build=profile["provenance"]["steam_build"],
        executable_bytes=len(exe),
        executable_sha256=EXE,
        carrier_sha256=PINS["3110"][1],
        sections=image.sections_info,
        runtime_function_entries=len(image.fn),
        profile_anchors_rva_length_sha256=sites,
    )
    print("Image", len(image.fn), hex(image.base), len(sites))
    for number in (0, 1, 3, 8, 14, 17):
        ar = Archive(number)
        table = ar.summary()
        binding[f"archive_{number}"] = dict(
            files=ar.pins,
            members=len(ar.members),
            unique=len({x[2] for x in table["members"]}),
            fixed_candidates=sum(bool(x[4]) for x in table["members"]),
        )
        print("Archive", number, binding[f"archive_{number}"]["fixed_candidates"])
        write(f"archive-{number:02d}.json", table)
        if number == 3:
            for i, b in enumerate(ar.members):
                hx = hits(b, p16(0xF2CA))
                if hx:
                    row = table["members"][i]
                    print(
                        i,
                        len(b),
                        row[3:],
                        len(hx),
                        [divmod(q - 8, row[4]) if row[4] else q for q in hx[:8]],
                    )
    write("binding.json", binding)
    print("MOV F2CA", [hex(x) for x in image.find(p32(0xF2CA))][:70])


if __name__ == "__main__":
    if len(sys.argv) == 1:
        survey()
    elif sys.argv[1] == "image":
        g = Image(sys.argv[2])
        for pair in sys.argv[3:]:
            a, *sizes = map(lambda s: int(s, 16), pair.split("+"))
            base = g.fnat(a)
            print(hex(a), "entry", hex(base or 0), "end", hex(g.fn.get(base, 0)))
            g.view(a, a + sizes[0] if sizes else g.fn[base])
    elif sys.argv[1] == "refs":
        g = Image(sys.argv[2])
        for k, v in g.refs([int(x, 16) for x in sys.argv[3:]]).items():
            print(hex(k), "refs", len(v), [f"{a:x}/{g.fnat(a) or 0:x}" for a in v][:120])
    elif sys.argv[1] == "rows":
        ar = Archive(int(sys.argv[2]))
        for spec in sys.argv[3:]:
            index, *which = map(int, spec.split("/"))
            rows = ar.rows(index)
            print(index, len(rows), len(rows[0]))
            for j in which or [0]:
                print(j, rows[j].hex(" ", 4))
    else:
        raise ValueError(sys.argv[1])
