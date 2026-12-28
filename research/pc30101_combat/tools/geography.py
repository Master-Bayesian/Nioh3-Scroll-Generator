"""Recover the map coordinate, region and static difficulty used by each placement."""

import struct
from bisect import bisect_left
from dataclasses import dataclass
from enum import Enum

from encounters import area_names, read_bank
from explore import texts
from lab import Archive, check, digest, f32, i32, u16, u32
from machine import fl
from motion_source import directory, i16, name_reference


class Origin(str, Enum):
    SIDE = "local_objective"
    MISSION = "mission"
    REGION = "region"
    NO_MAP = "no_grid"
    OUTSIDE = "outside_grid"
    UNKNOWN = "unknown_region"
    OVERRIDE = "runtime_level"


@dataclass
class Grid:
    record: bytes
    source: int
    key: int
    archive: int
    data: bytes
    width: int
    height: int
    runs: list

    @staticmethod
    def parse(r, i, key, archive, raw):
        width, height = u16(raw, 2), u16(raw, 4)
        start = 6 + 4 * height
        rows = []
        end = start
        for n in range(height):
            pos = start + u32(raw, 6 + 4 * n)
            check(pos == end, ("row start", archive, n, end, pos))
            extent = 0
            ends = []
            codes = []
            while extent < width:
                z, length = struct.unpack_from("<BH", raw, pos)
                check(length > 0, ("empty run", archive, n, pos))
                extent += length
                ends.append(extent)
                codes.append(z)
                pos += 3
            check(extent == width, "row coverage")
            end = pos
            rows.append((ends, codes))
        check(end == len(raw), ("grid tail", archive, end, len(raw)))
        return Grid(r, i, key, archive, raw, width, height, rows)

    def zone(self, x, y, flipped):
        bounds, zones = self.runs[self.height - 1 - y if flipped else y]
        return zones[bisect_left(bounds, x)]

    def locate(self, p, flipped=True):
        def axis(raw, start, extent, count):
            distance = fl(raw - fl(start))
            return fl(fl(distance / fl(extent)) * fl(count))

        u = axis(f32(p, 64), i32(self.record, 12), u32(self.record, 96), self.width)
        v = axis(f32(p, 72), i32(self.record, 16), u32(self.record, 100), self.height)
        x, y = int(u), int(v)
        if u < 0 or v < 0 or x >= self.width or y >= self.height:
            return x, y, -1, -1
        c = self.zone(x, y, flipped)
        if min(x, y) == 0 or x + 1 == self.width or y + 1 == self.height:
            return x, y, c, c
        up, down, left, right = (
            self.zone(m, n, flipped) for m, n in ((x, y - 1), (x, y + 1), (x - 1, y), (x + 1, y))
        )
        a = fl(fl(u - x) + fl(v - y)) > 1.0
        b = fl(u - x) < fl(v - y)
        final = c
        if up != c and up == left and (not a or (up == right and not b)):
            final = up
        if left != c and left == down and (b or (left == up and not a)):
            final = left
        if down != c and down == right and (a or (down == left and b)):
            final = down
        if right != c and right == up and (not b or (right == down and a)):
            final = right
        return x, y, c, final


class Atlas:
    def __init__(self, ar):
        self.ar = ar
        self.missions, self.files, self.labels, self.places = read_bank(ar)
        self.areas = area_names(ar)
        self.worlds = ar.rows(408, 208, 59)
        self.zone_rows = ar.rows(720, 216, 42)
        language = Archive(17)
        zh, en = (dict(texts(language[n])) for n in (131, 483))
        mapping = name_reference()
        storage = Archive(0)
        index = {k: i for i, k in enumerate(directory(storage))}
        src = {u32(b): u32(b, 40) for b in ar.rows(717, 52, 25)}
        self.maps = {}
        for i, r in enumerate(self.worlds):
            key = u32(r, 92)
            if not key:
                continue
            file_key = src[key]
            pos = index[mapping[file_key]]
            world = r[202]
            check(world not in self.maps, ("world", i, world))
            self.maps[world] = Grid.parse(r, i, key, pos, storage[pos])
        self.grid_info = [
            [
                k,
                g.source,
                g.key,
                src[g.key],
                g.archive,
                g.width,
                g.height,
                sum(len(a) for a, _ in g.runs),
                digest(g.data),
            ]
            for k, g in self.maps.items()
        ]
        print("grids", [z[:-1] for z in self.grid_info], flush=True)
        check(len(self.maps) == 5 and sum(z[7] for z in self.grid_info) == 115855, "grid shapes")
        self.regions = {}
        self.region_labels = []
        for j, r in enumerate(self.zone_rows):
            self.region_labels.append(
                [
                    j,
                    zh.get(u32(r, 76)),
                    en.get(u32(r, 76)),
                    r[138],
                    [u16(r, k) for k in range(140, 148, 2)],
                ]
            )
            for n, code in enumerate(r[202:210]):
                if not code:
                    continue
                k = (r[138], code)
                check(k not in self.regions, ("region collision", k))
                self.regions[k] = (j, n, i16(r, 104 + 4 * n))
        check(len(self.regions) == 114 and self.region_labels[37][1] == "日野江", "region bindings")

    def resolve(self, i, j, r, flipped=True):
        (mission,) = self.files[i]
        m = self.missions[mission]
        key = u16(r, 276)
        extra = i16(r, 214)
        meta = None
        if key:
            index, _, _, *base = self.areas[key]
            source = Origin.SIDE
            add = False
        elif u16(m, 346) == 2:
            world = m[348]
            if world not in self.maps:
                return Origin.NO_MAP, None, None, None, [world]
            meta = [world, *self.maps[world].locate(r, flipped)]
            code = meta[-1]
            if code == -1:
                return Origin.OUTSIDE, None, None, None, meta
            if (world, code) not in self.regions:
                return Origin.UNKNOWN, None, None, None, meta
            index, slot, delta = self.regions[(world, code)]
            meta.extend([slot, delta])
            base = [v + (delta if n < 3 else 0) for n, v in enumerate(self.region_labels[index][4])]
            source = Origin.REGION
            add = True
        elif u32(m, 64) & 0x5000000:
            return Origin.OVERRIDE, None, None, None, [hex(u32(m, 64))]
        else:
            index = mission
            base = [u16(m, z) for z in range(374, 382, 2)]
            source = Origin.MISSION
            add = not (u32(m, 64) & 0x800000)
        return source, index, [max(1, value + extra) for value in base], bool(add), meta
