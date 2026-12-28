"""Attach names only through the matching current resource, parameter and skill records."""

import json
from collections import Counter, defaultdict
from itertools import groupby

from lab import RECORDS, check, digest, write


def load(key):
    return json.loads((RECORDS / (key + ".json")).read_bytes())


def assemble():
    actions = load("action-rows")
    names = {r[0]: r for r in load("martial")["rows"] if r[0] != "0x0"}
    catalog = load("packet-catalog")
    packet = load("packet-rows")
    check(
        catalog["detail"]["sha256"] == digest((RECORDS / "packet-rows.json").read_bytes()),
        "input rows",
    )
    counts = Counter()
    sample = defaultdict(list)
    report = []
    for (resource, index, action), it in groupby(
        (r for r in packet if r[0] == "direct"), key=lambda r: tuple(r[1:4])
    ):
        group = list(it)
        old = actions[resource][index]
        check(old[:2] == [index, action] and len(group) == len(old[4]), "action tuple")
        skill = old[2]
        label = names.get(skill)
        zh = label[2] if label else None
        en = label[1] if label else None
        if zh and ("UNUSED" in zh or "DUMMY" in zh):
            zh = None
        if en and ("UNUSED" in en or "DUMMY" in en):
            en = None
        flags = {name: [] for name in catalog["columns"][11:16]}
        profiles = Counter()
        for pos, (hit, r) in enumerate(zip(old[4], group)):
            check(r[4] == pos and hit[0] == r[5] and hit[6:9] == r[6:9], "hit tuple")
            for name, value in zip(flags, r[11:16]):
                if value:
                    flags[name].append(pos)
            profiles[r[18]] += 1
        if not any(flags.values()):
            continue
        counts["with_any"] += 1
        counts["multiple_inputs"] += len(profiles) > 1
        ticket = [
            resource,
            index,
            action,
            skill,
            zh,
            en,
            len(group),
            *[ix for ix in flags.values()],
            dict(profiles),
        ]
        report.append(ticket)
        for name, positions in flags.items():
            if positions:
                counts[name + "_actions"] += 1
                counts[name + "_rows"] += len(positions)
                counts[name + "_named_actions"] += bool(zh)
                if zh and len(sample[name]) < 12:
                    sample[name].append(ticket)
    print("flags", counts, flush=True)
    for k in ("slot5", "bypass", "replace", "skip"):
        print(k, [r[4] for r in sample[k]][:6], flush=True)
    check(
        counts["replace_rows"] == 234
        and counts["bypass_rows"] == 242
        and counts["slot5_rows"] == 89,
        "linked coverage",
    )
    write(
        "packet-exceptions.json",
        dict(
            scope="Direct entries only. Positions start at zero inside the row list, not time. A skill can have several actions. A missing label stays unresolved.",
            counts=counts,
            columns="resource index action skill zh en hits slot5 bypass replace extra skip input_counts".split(),
            rows=report,
        ),
    )


if __name__ == "__main__":
    assemble()
