"""Check investment and earned-count projections on a fixed, paid contact sequence."""

from lab import check, write
from machine import q
from overall import init
from scene_weapons import load_record
from world_replay import control


def setup(vm):
    vm.buffer(0x4F300000, 4096)
    vm.constant(0x48F3848, q(0x4F300000), "selected world status")
    return vm


def contributions():
    paired = load_record("boon-source")["paired"]
    titles = load_record("title-source")
    data = {
        name: paired[i][4]
        for name, i in (("unranked", 1), ("earned", 0), ("spent", 3), ("purchased", 9), ("both", 8))
    }
    for i, k in enumerate(
        ("ki", "skill", "weight", "full", "spirit", "minimum", "ninja", "elemental")
    ):
        j = (0, 33, 35, 19, 22, 17, 4, 14)[i]
        data[k] = titles["singles"][j][2]
    data["titles"] = titles["controls"][1][2]
    data["combined"] = data["both"] + data["titles"]
    return data


def run(vm, label, groups, a=1, m=31):
    check(all(not d for k, x, d in groups), "raw group projection")
    r = control(vm, label, m, a, [row[:2] for row in groups], 0)
    print(m, label, r["panel"], r["ki"], r["scored_attack"], r["hits"], r["total"], flush=True)
    return r


def main():
    vm = setup(init())
    groups = contributions()
    rows = [run(vm, k, v) for k, v in groups.items()]
    index = {r["variant"]: r for r in rows}

    def same(labels):
        base, *others = [index[key] for key in labels.split()]
        check(all(r["damage"] == base["damage"] for r in others), labels)

    same("unranked purchased ki minimum ninja elemental spirit")
    same("earned spent both")
    check(len({(r["items"], r["ki"], r["hits"]) for r in rows}) == 1, "fixed item and hit count")
    check(
        [
            index[k]["total"]
            for k in ("unranked", "earned", "skill", "weight", "full", "titles", "combined")
        ]
        == [40973, 43118, 42580, 41974, 41943, 44552, 46910],
        "paid checks",
    )
    for r in rows:
        n = 150 if r["variant"] in ("earned", "spent", "both", "combined") else 0
        check(
            r["panel"][:3] == [3295, n, 4694 + n] and r["scored_attack"] == 3295 + n,
            "independent flat attack and defense",
        )
    write(
        "progress-replay.json",
        dict(
            scope="Projection of individual and simultaneous profile sources into one fixed, full-life, physical paid route. Investment, spent and earned controls are synthetic. No claim that a fresh character can afford all rows, or that a matched hit count means identical Ki cost.",
            panel="base additional defense luck conditional".split(),
            groups=groups,
            rows=rows,
        ),
    )
    write("progress-replay-native.json", vm.receipt())
    print("PASS", len(rows), sum(x["hits"] for x in rows))


if __name__ == "__main__":
    main()
