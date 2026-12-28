"""Project matched world contributions into the same inventory and retained route."""

from groups import add
from lab import check, p32, write
from machine import BANK, STATE, fl, q, same
from overall import init
from scene_weapons import load_record
from stock import make
from water_loadout import context, series


def control(vm, variant, mask, allocation, contributions, flag):
    vm.put(0x4F300000, p32(flag))
    check(vm.run(0x1F38DC) & 255 == flag, "world flag read")

    def append(world):
        for k, raw in contributions:
            add(world, k, raw)

    plan = make(vm, vm.stock, mask, 1, allocation, collect_more=append)
    proof = vm.bagproof[allocation, mask, 1]
    check(plan["refs"] == proof[0] and plan["payload"] == proof[1], "editor witness")
    p = plan["summary"]
    panel = [p[4], vm.val(STATE + 0x6C), p[5], vm.val(BANK + 0x224), vm.fp(BANK + 0x818)]
    check(vm.fp(BANK + 0x4A0) == 0.0, "secondary gate absent")
    context(vm)
    result = series(vm)
    damage = [int(r[12][2]) for r in result["packets"]]
    check(result["finished"] and sum(damage) == result["sums"][2], "paid attacks")
    return dict(
        active=flag,
        variant=variant,
        mask=mask,
        allocation=allocation,
        items=proof[1],
        panel=panel,
        ki=p[1],
        scored_attack=result["packets"][0][7],
        hits=len(damage),
        damage=damage,
        total=sum(damage),
    )


def main():
    area = load_record("area-source")
    region = load_record("region-source")
    selected = next(v[4] for v in area["rows"] if v[:3] == ["combined", 5, 0])
    old = next(v[4] for v in region["trials"] if v[:3] == [5, 800, 50])
    new = next(v[4] for v in region["trials"] if v[:3] == [5, 800, 75])
    bundles = {
        "none": [],
        "area": selected,
        "uncorrected": old + selected,
        "mapped": new + selected,
    }
    vm = init()
    vm.buffer(0x4F300000, 4096)
    vm.constant(0x48F3848, q(0x4F300000), "selected world status")
    rows = []
    for i in (0, 1):
        for m in (0, 31):
            for flag, label, z in [(s, k, v) for s in range(2) for k, v in bundles.items()]:
                check(all(not r[2] for r in z), "no collapsed maximum duplicates")
                record = control(vm, label, m, i, [r[:2] for r in z], flag)
                print(
                    i,
                    m,
                    flag,
                    label,
                    record["panel"],
                    record["scored_attack"],
                    record["hits"],
                    record["total"],
                    flush=True,
                )
                rows.append(record)
    for j in range(0, len(rows), 8):
        a, b, c, d, e, h, i, r = rows[j : j + 8]
        check(
            len({(x["items"], x["ki"], x["hits"]) for x in rows[j : j + 8]}) == 1,
            "identity and steps",
        )
        check(
            a["scored_attack"] + 109 == b["scored_attack"] == r["scored_attack"]
            and a["panel"][2] + 109 == b["panel"][2],
            "area contribution",
        )
        check(
            b["panel"][3] == a["panel"][3] + 284 and c["panel"][3] == b["panel"][3] + 9,
            "merged luck",
        )
        same(r["panel"][4], fl(40 * fl(0.001)), "conditional melee field")
        check(
            a["damage"] == e["damage"]
            and b["damage"] == h["damage"] == i["damage"] == c["damage"] == d["damage"],
            "paired switches",
        )
        check(r["total"] > i["total"] > a["total"], "active conditional")
    check(
        [rows[k]["total"] for k in (24, 25, 26, 27, 30, 31)]
        == [40973, 42579, 42579, 42579, 42579, 43899],
        "reference totals",
    )
    write(
        "world-replay.json",
        dict(
            scope="Current synthetic inventory references on four choices. Selected area totals, world mode, and a controlled active-world bit are independent inputs. No natural purchase or location claim.",
            panel="weapon extra defense luck conditional".split(),
            groups=bundles,
            rows=rows,
        ),
    )
    write("world-replay-native.json", vm.receipt())
    print("PASS", len(rows), sum(r["hits"] for r in rows))


if __name__ == "__main__":
    main()
