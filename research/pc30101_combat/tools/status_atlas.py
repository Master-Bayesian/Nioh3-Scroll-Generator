"""Classify constructed statuses through their own +0x78 virtual and the owner walk."""

from collections import Counter, defaultdict

from explore import texts
from lab import Archive, check, digest, p32, u16, u32, write
from machine import (
    ACTOR,
    NODE,
    Lab,
    q,
)
from status_domain import MEM
from status_factory import init, make, mirror

SAMPLES = (-0.1, 0.0, 0.1)


def bank(vm, items):
    check(len(items) < 256 and all(a[0] <= b[0] for a, b in zip(items, items[1:])), "map order")

    def point(i):
        return NODE + 0x100 + i * 0x40

    def append(lo, hi, up):
        if lo == hi:
            return NODE
        mid = (lo + hi) // 2
        p = point(mid)
        k, obj = items[mid]
        left_child = append(lo, mid, p)
        r = append(mid + 1, hi, p)
        vm.put(p, q(left_child) + q(up) + q(r) + q(0) + q(k) + q(obj))
        return p

    root = append(0, len(items), NODE)
    vm.put(
        NODE,
        q(point(0) if items else NODE)
        + q(root)
        + q(point(len(items) - 1) if items else NODE)
        + b"\0\1",
    )
    vm.put(MEM + 0x368, q(NODE) + q(len(items)))


def count(vm, mem=MEM):
    return vm.run(0x230CDFC, rcx=mem, limit=90000)


def inspect(vm, k, v):
    obj = make(vm, k, v)
    if obj is None:
        return None
    p, table = obj["ptr"], obj["table"]
    test = mirror(vm, table, 0x78)
    t = vm.run(mirror(vm, table, 0x28), rcx=p)
    ok = vm.run(test, rcx=p) & 255
    bank(vm, [(k, p)])
    tag = vm.peek(p + 0x14, 2)
    before = count(vm)
    vm.put(p + 0x14, bytes([tag[0] | 1, tag[1] | 8]))
    suppress = count(vm)
    vm.put(p + 0x14, bytes([tag[0] & 254, tag[1] & 247]))
    inactive = count(vm)
    vm.put(p + 0x14, tag)
    check(
        ok <= 1 and before == ok * (tag[0] & 1) and suppress == ok and not inactive,
        ("count", hex(k), tag, ok, before, suppress, inactive),
    )
    return [t, ok, tag.hex(), before, vm.fp(p + 0xA8) if table == 0x3DD2608 else None]


def main():
    vm = Lab()
    init(vm)
    owner_view = NODE + 0x1D000
    vm.put(ACTOR + 0xE8, q(owner_view))
    variations = []
    special = make(vm, 0x26E)
    mirror(vm, special["table"], 0x78)
    bank(vm, [(0x26E, special["ptr"])])
    for mode in [0, 1, 2, 3, 4, 255]:
        for flags in [0, 1, 2, 3]:
            vm.put(owner_view + 0x80, p32(mode))
            vm.put(ACTOR + 0x188, p32(flags))
            result = count(vm)
            check(
                result == int(mode == 1 or (mode in (0, 3) and bool(flags & 2))), "owner classifier"
            )
            variations.append([mode, flags, result])
    vm.put(owner_view + 0x80, p32(0))
    vm.put(ACTOR + 0x188, p32(0))
    a = Archive(17)
    cn, en = (dict(texts(a[i])) for i in (376, 170))
    extra_cn, extra_en = (dict(texts(a[i])) for i in (571, 70))
    targets = defaultdict(list)
    sources = []
    for key, data in vm.sources.items():
        target = u16(data, 42)
        targets[target].append(hex(key))
        sources.append([hex(key), hex(target), *[u32(data, off) for off in (24, 0, 8, 12, 20)]])
    out = []
    stops = Counter()
    for k, d in vm.desc.items():
        title = u32(d, 0)
        zh = cn.get(title) or extra_cn.get(title)
        name = en.get(title) or extra_en.get(title)
        desc = u32(d, 4)
        desc_zh = cn.get(desc) or extra_cn.get(desc)
        desc_en = en.get(desc) or extra_en.get(desc)
        check(
            bool(title) == bool(zh) == bool(name) and bool(desc) == bool(desc_zh) == bool(desc_en),
            ("message availability", k),
        )
        r = dict(
            key=hex(k),
            title_key=hex(title),
            description_key=hex(desc),
            zh=zh,
            en=name,
            title_resource=[
                376 if cn.get(title) else 571 if zh else None,
                170 if en.get(title) else 70 if name else None,
            ],
            description_resource=[
                376 if cn.get(desc) else 571 if desc_zh else None,
                170 if en.get(desc) else 70 if desc_en else None,
            ],
            description_zh=desc_zh,
            description_en=desc_en,
            flags=hex(u32(d, 8)),
            flag8=bool(u32(d, 8) & 8),
            sources=targets.get(k, []),
        )
        try:
            probes = [inspect(vm, k, v) for v in SAMPLES]
            if any(probes):
                check(all(probes) and len({e[0] for e in probes}) == 1, "type drift")
                r.update(
                    type=probes[0][0],
                    classified=[e[1] for e in probes],
                    tags=[e[2] for e in probes],
                    counted=[e[3] for e in probes],
                    field_a8=[e[4] for e in probes],
                )
            else:
                r.update(type=None, classified=None)
            out.append(r)
        except (ValueError, KeyError, IndexError) as exc:
            label = str(exc)
            if not stops[label] and len(stops) < 10:
                print(hex(k), label, flush=True)
            stops[label] += 1
    mode = Counter(tuple(x["classified"] or ()) for x in out)
    print(
        "keys",
        len(out),
        "types",
        len({x["type"] for x in out if x["type"] is not None}),
        "stops",
        len(stops),
        sum(stops.values()),
        "mode",
        mode,
    )
    print(
        "mismatch",
        [
            (v, sum(r["classified"] is not None and r["classified"][i] != r["flag8"] for r in out))
            for i, v in enumerate(SAMPLES)
        ],
    )
    print("unbound", [hex(x) for x in targets.keys() - vm.desc.keys()])
    if stops:
        raise ValueError("unresolved atlas")
    check(not targets.keys() - vm.desc.keys(), "missing descriptor")
    check(len(sources) == 477 and len(out) == 289 and len(targets) == 245, "status domain")
    coverage = {
        k: sum(bool(r[k]) for r in out) for k in ("zh", "en", "description_zh", "description_en")
    }
    check(list(coverage.values()) == [250, 250, 246, 246], "incomplete localized bindings")
    for record in out:
        for field in ("description_zh", "description_en"):
            value = record.pop(field)
            record[field + "_sha256"] = digest(value.encode()) if value else None
    print("labels", coverage, Counter(tuple(x["title_resource"]) for x in out))
    write(
        "status-atlas.json",
        dict(
            owner_variant_26e=variations,
            samples=SAMPLES,
            localization=coverage,
            source_columns=["source", "target", "mode", "raw_0", "rate_8", "raw_12", "rate_20"],
            sources=sources,
            rows=out,
        ),
    )
    write("status-atlas-native.json", vm.receipt())


if __name__ == "__main__":
    main()
