"""Generate the versioned, review-sized evidence index from completed offline checks."""

import json
from collections import defaultdict

from lab import PINS, RECORDS, Image, check, digest, write


def read_record(key):
    return json.loads((RECORDS / (key + ".json")).read_bytes())


def take(record, names):
    return {k: record[k] for k in names.split()}


def spine():
    get = read_record
    b = get("binding")
    image = Image()
    check(b["carrier_sha256"] == PINS["3110"][1], "pin")
    p = get("pointer-check")
    r = get("rea-seeds")
    checks = {}
    anchors = {}
    batches = defaultdict(list)
    for batch in r["runs"]:
        for a, k, _, signature, _ in batch["entries"]:
            check(signature == digest(image.at(int(a, 16), 24)), a)
            if not k.startswith("excluded_"):
                batches[a].append(batch["batch"])
    scripts = sorted(RECORDS.glob("*-native.json"))
    linked = ["contact-chain", "unified", "whole-contacts"]
    for path in scripts + [RECORDS / (name + ".json") for name in linked]:
        record = json.loads(path.read_bytes())
        receipt = record["receipt"] if path.stem in linked else record
        spans = receipt["ranges"]
        for row in spans:
            a = int(row["start"], 16)
            z = int(row["exclusive_end"], 16)
            check(digest(image.at(a, z - a)) == row["sha256"], "range identity")
        check(
            receipt["blocks"] > 0 and sum(receipt["completed"].values()) > 0, "no successful starts"
        )
        checks[path.stem.removesuffix("-native")] = dict(
            sha256=digest(path.read_bytes()),
            successful_calls=sum(receipt["completed"].values()),
            executed_blocks=receipt["blocks"],
            allowed_ranges=len(spans),
        )
    for a in (
        0x69A814,
        0x230CDFC,
        0x2312750,
        0x230D83C,
        0x2491D94,
        0x317F58,
        0x6FDB28,
        0x59C114,
        0x3149C8,
        0x316E5C,
        0x317D08,
        0x31604C,
        0x316288,
        0x71601C,
        0x716B38,
        0x25078D4,
        0x25096A8,
        0x931878,
        0x69E707,
        0x6A4101,
        0x6A4901,
        0x3DC598,
        0x3DD980,
        0x3DBDE4,
        0x12207F5,
        0x25170C,
        0x251108,
        0x2518C4,
        0x251F04,
        0x210440,
        0x355B70,
        0x69CBD8,
        0x6A1819,
        0x56EEF7,
        0x3F1378,
        0x1E4962C,
        0x21A1C1C,
        0x3C30A4,
        0x21D3FC,
        0x21D488,
        0x92F91C,
        0x9312A8,
        0xA53778,
        0x931795,
        0x699158,
        0x69ABAA,
        0x69B6B2,
        0x69BE05,
        0x109A530,
        0x109A5F0,
        0x69BEE8,
        0x31569C,
        0x99D68C,
        0x253E74,
        0x69BFEE,
        0x6A2613,
        0x6A49E3,
        0x6A4CC3,
        0x6A4D1E,
        0x18868C,
        0x699744,
        0x7141A8,
        0x7141F0,
        0x315E28,
        0x714334,
        0x714500,
        0x714568,
        0x7145AC,
        0x315D90,
        0x316567,
        0x316ABC,
        0x316B14,
        0x316A4C,
        0xA6BE34,
        0x1BE690C,
        0x1DC6444,
        0x1DC6478,
        0x31341C,
        0x31355C,
        0x314820,
        0x314F80,
        0x6B3D3C,
        0x6B3E10,
        0x1BD76D2,
        0x311144,
        0x3143EC,
        0x3145EE,
        0x316354,
        0x317030,
        0x317614,
        0x317691,
        0x31775C,
        0xA40FA0,
        0x230E140,
        0x1BE426A,
        0x4EEAC8,
        0x4EDEB4,
        0x6B4838,
        0x32B4E0,
        0x4EF48C,
        0x4EF8C0,
        0x4EFA9E,
        0x6A3E4E,
        0x6A40BE,
        0xABB50C,
        0x3137CC,
        0x4EF473,
        0x4EF508,
        0x4EF89C,
        0x301894,
        0x3026F4,
        0x69D124,
        0x6A2AFB,
        0x6A43D0,
        0x1CB72E4,
        0xA3FED0,
        0x1C48F2A,
        0x31778D,
        0x3177C1,
        0x2311860,
        0x2311E18,
        0x69F949,
        0x69DCA6,
        0x6A3629,
        0x6A3672,
        0x6A19A6,
        0x938ECE,
        0x938F76,
        0x938FFE,
        0x230C3D8,
        0x23139DC,
        0x230C4F8,
        0x228E22C,
        0x230EEF0,
        0x230DD9C,
        0x2319F5C,
        0x2319FC4,
        0x2545FC,
        0x25144E,
        0x1BE45F5,
        0x1BE1F70,
        0x1BE3F3E,
        0x69CD3E,
        0x92D130,
        0x92D4B0,
        0x698B74,
        0x318F48,
        0x319784,
        0x3198AE,
        0x3199AC,
        0x3183C0,
        0x318C0C,
        0x318C88,
        0x319C2C,
        0x31A5C8,
        0xDD8810,
        0x3F10E4,
        0x97EE38,
        0xD10EE0,
        0x59A248,
        0x59A40C,
        0x59A478,
        0x59A4E8,
        0x6A0248,
        0x6A050D,
        0x31AD98,
        0x59E270,
        0x59E2DC,
        0x59E3E4,
        0x59748C,
        0x596E90,
        0x1DCABC4,
        0x596EC4,
        0x597140,
        0x5972C0,
        0x3469EC,
        0x347ECC,
        0xB0804C,
        0x11BB0A0,
        0x316A4C,
        0x316ABC,
        0x3DD767,
        0x7C58C0,
        0x7C5AE4,
        0x6FA2A8,
        0x6FAA08,
        0x18BC18,
        0x6FC954,
        0x6FB094,
        0xAE7700,
        0x1C5F364,
        0x6C3DEC,
        0x1BD8496,
        0x7C5700,
        0x18B918,
        0x219CEC,
        0x6FB888,
        0x6FAFDC,
        0x6FAE70,
        0x3F3190,
        0x6FB92C,
        0x253688,
        0x6FC484,
        0x6F9F8C,
        0x21A9B0,
        0x22FBC40,
        0x6C5D44,
        0x6F6FC0,
        0x6F7004,
        0x6F7118,
        0x597E70,
        0x5880CC,
        0x58858C,
        0x5898C4,
        0x23FFFD0,
        0x2045144,
        0x315898,
        0x315C90,
        0x313CA0,
        0x31415C,
        0xACE8F4,
        0x320578,
        0x6F5790,
        0x6F60A8,
        0x6F77F8,
        0x5383AC,
        0x25893C,
        0x258184,
        0x6F9118,
        0x69A53C,
        0x69A6B0,
        0xE9E498,
        0x2422F54,
        0x2422AD0,
        0x2421C1C,
        0x24222BC,
        0x242189C,
        0x24224E8,
        0x69C18D,
        0x932AF6,
        0x932D91,
        0x93411E,
        0xA97698,
        0x6F9088,
        0x934733,
        0x3F1F5C,
        0x18A384,
        0x1B2B35C,
        0x18A254,
        0x18A34C,
        0xA68AD4,
        0xA68AEC,
        0x1AFD058,
        0x1888CC,
        0x2506D0,
        0x189304,
        0x24FC24,
        0x355B70,
        0x231BFB0,
        0x231CDA4,
        0x231C608,
        0x2287BBC,
        0xB0A1B4,
        0x320754,
        0x2421A68,
        0x2421DE8,
        0x2421F9C,
        0x1BDEE76,
        0x1BE446F,
        0x1BDF950,
        0x1BDFEC9,
        0x60DD0,
        0x3F490C,
        0x4EE49C,
        0x4EE9F8,
        0x3C7AAC,
        0x2311A8C,
        0x3482C4,
        0x71FDDC,
        0x230ED68,
        0x230CE8C,
        0x1BE7E98,
        0x23246B8,
        0x231C800,
        0x2321650,
        0x2316178,
        0xA80E84,
        0x3DA7F8,
        0x3DA9CB,
        0xA75454,
        0xA754C4,
        0x1896EF,
        0x189C62,
        0x18A254,
        0x6B838D,
        0x6B860D,
        0x6B930C,
        0x2EB800,
        0x3C3070,
        0x3C3141,
        0x70E384,
        0x70DFDC,
        0x70DFC4,
        0x3DB12F,
        0x32EE77,
        0x70CEE8,
        0x3D990C,
        0x32C0D4,
        0x98C188,
        0xABCB04,
        0x6FCFDC,
        0x263184,
        0x2631E4,
        0x6991DC,
        0x20F418,
        0x5F9715,
        0xAAEC08,
        0x6B8D69,
        0x6B8DB4,
        0xAC383C,
        0x3F3184,
        0x6B8DB9,
        0x3145EE,
        0x314669,
        0x6F7624,
        0x258598,
        0x6FD894,
        0x5844EC,
        0x58576C,
        0x6FD994,
        0x6FD668,
        0x6FD6F8,
        0x4EDEB4,
        0x254AA0,
        0x319A7E,
        0x319AED,
        0x932AF2,
        0x934114,
        0x934733,
        0x6B53EC,
        0x118240C,
        0x1182430,
        0x2414460,
        0x1FF682C,
        0x1FF9C40,
        0x240CD08,
        0x23EB43C,
        0x1FB61E4,
        0x1FD5958,
        0x1E59B4,
        0x1D51378,
        0x1FD853C,
        0x23FE53C,
        0x319261,
        0x1BE317B,
        0x599700,
        0x111F4D0,
        0x111F70F,
        0x1137D30,
        0x111D25F,
        0x1135290,
        0x23A00B0,
        0xA67DC8,
        0x701D9C,
        0x1129730,
        0x9A642C,
        0xA65404,
        0xADD79C,
        0xA4243C,
        0xA67D34,
        0xA55C24,
        0x31B788,
        0x3F03B0,
        0x3F049C,
        0x31842C,
        0x1E35B4,
        0x31BE60,
        0x3F0318,
        0x3F02B8,
        0x230B768,
        0x230BDD8,
        0x230BB6C,
        0x230CEC8,
        0x231B178,
        0x1DCF01C,
        0x56E088,
        0xA76FC0,
        0x1C50D1E,
        0x2554150,
        0x25541A8,
        0x25773C,
        0x1B400C6,
        0x617264,
        0x316586,
        0x6FDBF2,
        0x1BE0381,
        0x18868C,
        0x18864C,
        0x4EEE53,
        0x931795,
        0x930490,
        0x580544,
        0x25F2A60,
        0x25F243C,
        0x70B6EC,
        0x1BE6004,
        0x1877D8,
        0x187814,
        0x188184,
        0x251DF0,
        0x21062E,
        0x939FA3,
        0xABB628,
        0x2308150,
        0x25010C,
        0x250194,
        0x7165F0,
        0x1BE6E02,
        0x7166B4,
        0x71F290,
        0x6E1390,
        0xA80E84,
        0xA81280,
        0xA80490,
        0x348B00,
        0x186F7B,
        0x240AC6C,
        0x240AA08,
        0x347ECC,
        0x2319328,
        0x2316824,
        0x231FE70,
        0x250A880,
        0x582118,
        0x9324CC,
        0x231D564,
        0x6F9088,
        0x251108,
        0x231E3D8,
        0x231B6EC,
        0x254C78,
        0x2552F0,
        0x255478,
        0x2553D8,
        0x18889C,
        0x1CB70F8,
        0x69A0AC,
        0x69D83C,
        0x69D907,
        0x6A1064,
        0x599640,
        0x18C28C,
        0xAFEDA8,
        0x18C238,
        0xAFEDC0,
        0x93B6C2,
        0x92EAC8,
        0x599800,
        0x599BD4,
        0x9A8B40,
        0x261EB0,
        0x261908,
        0x18BD44,
        0x18BF6C,
        0x2307A14,
        0x23079A0,
        0x231925C,
        0x2319150,
        0x2319804,
        0x23198D4,
        0x231CA08,
        0x231C97C,
        0x25F4700,
        0x3DB0F8,
        0xCFD54,
        0x6E1064,
        0x20E748,
        0x9812A8,
        0x211100,
        0x109E990,
        0x3206C0,
        0x3206F0,
        0x1748F0,
        0x189FC0,
        0x932B03,
        0x932D9A,
        0x934DCA,
        0xA580D4,
        0xA581D0,
        0xB0D260,
        0x188DC0,
        0x2500D0,
        0x1CBCD44,
        0xAC1C3C,
        0x5995D0,
        0x5995F4,
        0x92F339,
        0x716BE4,
        0x716D4C,
        0x257820,
        0x257A74,
        0x319B65,
        0x71C6FC,
        0x113869C,
        0x1C70058,
        0x6A0622,
        0x2311210,
        0x1CB6718,
        0x1CB5088,
        0x1CB68FC,
        0x1CBE79C,
        0x230B754,
        0x2307ABC,
        0x24F498,
        0x1C5B8FE,
        0x11395FA,
        0x1139A0A,
        0x112E7AD,
        0x112E8B7,
        0x11352C0,
        0x1135D95,
        0x319048,
        0x3194E6,
        0x580BC0,
        0x58132C,
        0x58B184,
        0xA73D80,
        0xA3C27C,
        0x589D58,
        0x58A1BC,
        0x71D3BC,
        0x1DCF510,
        0x1F38DC,
        0x1E49780,
        0x1E498A0,
        0x1E49B10,
        0xA73CF8,
        0xA790B0,
        0x3F1910,
        0x3F168C,
        0x3F1418,
        0x3F1770,
        0x1DCFF00,
        0x24B1F00,
        0x3F18D0,
        0x1E3431C,
        0x2400588,
        0x1CB7A30,
        0x1EE670C,
        0x1EE7C28,
        0x585698,
        0x585038,
        0x204754,
        0x31AAF8,
        0x31AEA0,
    ):
        key = hex(a)
        entry = image.fnat(a)
        anchors[key] = dict(
            unwind_start=hex(entry) if entry else None,
            rea_batches=batches.get(key) or batches.get(hex(entry or 0), []),
            sha256_first_24=digest(image.at(a, 24)),
        )
    c = get("clans")
    comp = get("clan-comparison")
    stat = get("positive-effects")
    g = get("groups")
    w = get("worn")
    s = get("slot-bounds")
    m = get("martial")
    a = get("selection")
    h = get("hit-packet")
    y = get("soul-cores")
    v = get("curves")
    check((len(c["rows"]), c["raw_comparisons"]) == (100, 2000), "clans")
    check(
        [x[-1] for x in comp["frontier"]] == [6] * 8
        and stat["grade_then_percent"][11][6:8] == [9.4, 10.4],
        "clan crossover",
    )
    check((len(g["rows"]), g["stops"]) == (1260, {}), "groups")
    check(
        sum(s["listed_counts"].values()) == 407
        and s["listed_counts"]["accessory"] == 9
        and not s["simultaneous_reduced_fives"],
        "members",
    )
    check(
        (len(m["rows"]), m["summary"]["candidate"], a["packet_chain"]["checks"])
        == (1191, 353, 585),
        "skill coverage",
    )
    check(
        sum(h["checks"].values()) == 4356 and h["direct_keys"] == 90 and len(h["options"]) == 95,
        "packet",
    )
    check(
        (len(y["rows"]), y["line_predicates"], y["aggregate"]["complete_group_calls"])
        == (96, 6136, 536),
        "cores",
    )
    selected = take(
        b, "build steam_build executable_sha256 carrier_sha256 sections runtime_function_entries"
    )
    selected["profile_sites"] = len(b["profile_anchors_rva_length_sha256"])
    selected.update({k: d for k, d in b.items() if k.startswith("archive_")})
    out = dict(
        format=1,
        version="PC 3.01.01",
        date_utc="2026-12-28",
        boundary="Pinned local archive, x64 instructions and bounded emulation with synthetic inputs. No player save, live-hit, gameplay uptime or optimizer acceptance claim.",
        build=selected,
        pointer_bases=[p["rankings"][0], p["rankings"][-1]],
        virtual_slot_examples=p["slots"],
        rea=take(
            r,
            "provider scope batches requests returned excluded_failures excluded_batches code_probes distinct_rvas kinds excluded_replaced_by",
        ),
        anchors=anchors,
        native_receipts=checks,
        receipt_note="Completed harness calls include repeated probes and resource binding. A listed allowed range can contain unexecuted instructions. The ranges in the private harness are half-open.",
        curves={
            k: take(v[k], "keys calls identical_duplicate_abscissas") for k in ("matrix", "linear")
        },
        clans=dict(
            raw_comparisons=c["raw_comparisons"],
            thresholds=c["thresholds"],
            columns=c["columns"],
            examples=[x for x in c["rows"] if x[4] in ("0xf2ca", "0x8a17", "0xe890")],
            n=stat["curve_count_columns"],
            percent_by_grade=stat["grade_then_percent"][4:13],
            first_column="grade",
            frontier_columns=comp["frontier_columns"],
            frontier=comp["frontier"],
        ),
        collection=g["collection"],
        dispatcher=g["results"],
        sets=dict(
            scenarios=get("sets")["counts"],
            worn=w["counts"],
            membership=take(
                s,
                "declared_counts listed_counts considered pass_capacity max_combined simultaneous_reduced_fives",
            ),
            duplicate_example_columns=w["clan_set_columns"],
            duplicate_example=w["clan_set"][0],
        ),
        arts=dict(
            rules=m["summary"],
            matched_pairs=a["packet_chain"]["counts"],
            exceptional_selections=a["packet_chain"]["no_enhanced_link"],
            conditional=a["conditional"]["counts"],
            arts_subsets=len(a["arts_terms"]["rows"]),
            rank5=v["hell"][5],
        ),
        first_packet=dict(
            **take(h, "scope start exclusive_end checks channel_columns"),
            direct_keys=h["direct_keys"],
            options_including_helpers=len(h["options"]),
            examples=take(
                h["examples"],
                "independent_floors separate_caps ki_shared leave_one ki_break_both physical_enhanced ki_enhanced hell_and_enhanced",
            ),
        ),
        cores=dict(
            **take(
                y,
                "magic_thresholds stage_ceilings plus_offset line_predicates columns raw_pair_order",
            ),
            items=len(y["rows"]),
            collector_calls=y["aggregate"]["complete_group_calls"],
            example=next(x for x in y["rows"] if x[0] == "0x9443"),
        ),
    )
    check(len(out["clans"]["examples"]) == 3, "benefit keys")
    catalog = get("actions")
    delta = get("action-changes")
    probes = get("motion-probes")
    hit = get("collisions")
    check(
        (
            catalog["totals"]["actions"],
            catalog["comparison"]["direct_rows"],
            probes["probes"]["timed"],
        )
        == (12210, 80, 44811),
        "motions",
    )
    check(probes["probes"]["direct"] == hit["summary"]["direct"] == 12505, "direct")
    out["actions"] = dict(
        **take(catalog, "totals comparison"),
        differences=delta["counts"],
        transition_classes=delta["transition_difference_kinds"],
        probes=probes["probes"],
        unresolved=probes["unresolved_single_file"],
        collisions=hit["summary"],
        receiver=hit["two_bit_pass_counts_by_receiver"],
        synthetic=take(hit["synthetic"], "group_controls history_controls history_true"),
    )
    atlas = get("status-atlas")
    hist = get("status-history")
    pairs = get("status-pairs")
    sw = get("clan-switch")
    check(
        (len(atlas["sources"]), len(atlas["rows"]), len(pairs["pairs"]), len(sw["rows"]))
        == (477, 289, 4225, 960),
        "status checks",
    )
    src = {x[1] for x in atlas["sources"]}
    check(len(src) == 245 and src <= {r["key"] for r in atlas["rows"]}, "status targets")
    made = [r for r in atlas["rows"] if r["type"] is not None]
    out["statuses"] = dict(
        source_count=len(atlas["sources"]),
        target_count=len(src),
        descriptors=len(atlas["rows"]),
        constructed=len(made),
        types=len({r["type"] for r in made}),
        classification_inputs=atlas["samples"],
        changed=sum(len(set(r["classified"])) > 1 for r in made),
        labels=atlas["localization"],
        pairs=pairs["counts"],
        identity=hist["identity"]["counts"],
        expiry=hist["lifecycle"]["expiry"][0],
    )
    out["clans"]["switch"] = dict(
        columns=sw["columns"],
        cases=len(sw["rows"]),
        actor_split=len(sw["split"]),
        max_step_examples=[r for r in sw["rows"] if r[0] in (6, 14) and r[2] == 7],
    )
    pb = get("progress-bonuses")
    med = get("medicine")
    check((pb["tracks"], pb["value_checks"], med["checks"]) == (405, 1890, 684), "progress checks")
    out["kodama_merit"] = dict(
        **take(pb, "tracks value_checks ui regions"),
        rewards=[take(r, "key group costs cumulative values") for r in pb["groups"]],
        trigger_checks=med["checks"],
        controls=len(med["controls"]),
        mixed=med["mixed"],
    )
    filters = get("packet-filters")
    prototypes = get("actor-geometry")
    check(
        (len(prototypes["rows"]), prototypes["pointers"], prototypes["probes"])
        == (1163, 2326, 8141),
        "geometry",
    )
    out["geometry"] = dict(
        **take(prototypes, "pointers misses probes summary angles widths columns"),
        records=[
            x
            for x in prototypes["rows"]
            if x[0] in (358668, 345505, 947280, 492278, 656503, 665148, 470529, 598115, 307259)
        ],
        sources=filters["provenance"],
        angles_checked=filters["direction"],
        flag_counts=filters["flags"]["counts"],
        scene=filters["scene"],
    )
    scale = get("damage-scale")
    hits = get("contacts")
    check((hits["counts"]["direct"], hits["counts"]["global"]) == (12505, 877), "attack references")
    check(
        (
            scale["residual"]["checks"],
            sum(scale["core"]["cases"].values()),
            scale["early"]["checks"],
        )
        == (572, 4928, 612),
        "compression",
    )
    out["damage_scale"] = dict(**take(scale, "rates residual core early"), row_replay=hits)
    out["defaults"] = {
        k: take(row, "window constants preserved constant_mask_sha256")
        for k, row in get("reset")["sections"].items()
    }
    chain = get("contact-chain")
    united = get("unified")
    full = get("whole-contacts")
    extreme = get("whole-contact-rows")
    check(
        (len(chain["modifiers"]), len(chain["elements"]), chain["tail"]["rewritten"])
        == (65, 300, 30),
        "return controls",
    )
    check(
        [q["receipt"]["completed"]["0x69a814"] for q in (chain, united, full)]
        == [616, 1920, 13387],
        "full returns",
    )
    check(
        full["detail"]["sha256"] == digest((RECORDS / "whole-contact-rows.json").read_bytes()),
        "catalog identity",
    )
    check(
        [x[11] for x in full["hatchets"]] == [350, 394, 439, 483, 2212, 239, 261, 284, 306, 2212],
        "current engine comparison",
    )
    check(
        len(extreme) == 13387 and [x[5] for x in extreme if x[-1] == 0] == [279, 876],
        "terminal examples",
    )
    check(
        [x[-1] for x in united["rows"] if x[1] == 6 and x[3] == 7 and not x[6]]
        == [772, 852, 851, 851, 851, 854, 929, 929],
        "swap example",
    )
    out["full_hit"] = dict(
        **take(chain, "inventory encoding prototype_columns prototypes modifier_columns"),
        modifiers=[x for x in chain["modifiers"] if x[1] == 50],
        element_columns=chain["element_columns"],
        elements=[r for r in chain["elements"] if r[0] == 0 and r[1] in (0, 7, 22)],
        tail=dict(
            **take(chain["tail"], "controls columns rewritten"),
            controls_grid=len(chain["tail"]["grid"]),
            examples=[
                r
                for r in chain["tail"]["grid"]
                if r[0] in (309, 310, 350, 878, 879) and r[1] == 100 and r[2] == r[3] == 1
            ],
        ),
        clan=dict(
            **take(united, "scope ordered_sources columns"),
            trials=len(united["rows"]),
            selected=[r for r in united["rows"] if r[1] in (0, 5, 6, 10, 14) and r[3] == 7],
        ),
        catalog=dict(
            **take(full, "scope detail columns counts scratch_writes hatchets"),
            lethal=[x for x in extreme if x[-1] == 0],
        ),
    )
    pieces = get("item-scalars")
    matrix = get("item-scalar-rows")
    check(
        len(matrix) == 1721
        and pieces["detail"]["sha256"] == digest((RECORDS / "item-scalar-rows.json").read_bytes()),
        "scalar matrix",
    )
    check(list(pieces["checks"].values()) == [19748, 41811, 12822, 3638, 810], "piece checks")
    example = [
        r
        for r in pieces["remodel"]
        if r[0] == "0xe990" and r[1] == 5 and r[2] == 30 and r[3] <= r[4]
    ]
    check(
        [(r[5], r[7][0], r[-1]) for r in example]
        == [(532, 2, 10), (562, 11, 10), (577, 2, 16), (592, 20, 10), (607, 11, 16), (622, 2, 22)],
        "helmet",
    )
    out["equipment_values"] = dict(
        **take(
            pieces,
            "scope summary checks item_columns profiles point_columns curve_columns columns remodel_columns detail",
        ),
        rows=[
            r for r in matrix if r[0] in ("0x9f24", "0xf49c", "0x5ef1", "0xe990", "0x5ef", "0x61b2")
        ],
        katana=[r for r in pieces["points"] if r[0] == "0x9f24" and r[7] == 0],
        headband=example,
    )
    attr = get("weapon-attributes")
    collector = get("weapon-collector")
    alloc = get("allocation")
    check(
        len(attr["keys"]) == 643
        and attr["permutations"] == 10080
        and attr["releases"] == sum(attr["allocations"].values()) == 68754,
        "weapon masks",
    )
    check(
        alloc["calls"] == 749
        and len(alloc["replays"]) == 663
        and alloc["family"]["probes"] == 20416
        and alloc["grid_count"] == 1274196,
        "allocation counts",
    )
    check(collector["calls"] == 476 and len(alloc["grid"]["300"][3]) == 7, "weapon collector")
    out["scaling"] = dict(
        **take(
            attr,
            "scope level_queries flat_from_200 input_values permutations attenuation_probes releases key_columns",
        ),
        examples=[x for x in attr["keys"] if x[0] in ("0x9f24", "0x39d9", "0xf49c", "0x4897")],
        curve_including_zero=attr["curve_first_201"],
        collector=take(collector, "scope order stats points vector calls"),
        allocation=dict(
            **take(
                alloc,
                "scope example item grid_count grid_format replay_columns permutation_controls borrow_columns borrow_points calls",
            ),
            budgets={
                str(n): alloc["grid"][str(n)]
                for n in (15, 30, 60, 120, 150, 225, 300, 375, 450, 525, 600)
            },
            replays=[x for x in alloc["replays"] if x[0] in (150, 300, 450)],
            borrow=[x for x in alloc["borrow"] if not any(x[1:4])],
            family=dict(
                **take(alloc["family"], "probes items_by_family values columns outcomes"),
                examples=[x for x in alloc["family"]["examples"] if x[2] == 0 and x[3] == 3],
            ),
        ),
    )
    guard = get("guardians")
    check(
        guard["calls"] == 3441 and len(guard["matrix"]) == 2320 and guard["lion"][:2] == [67, 72],
        "guardian pass",
    )
    out["spirits"] = dict(
        **take(
            guard,
            "scope checks line_format sample_format lion roster flag_columns set_columns matrix_columns calls",
        ),
        spirits=[x for x in guard["rows"] if x["id"] in (3, 45, 465)],
        scalar_checks=len(guard["matrix"]),
        swap_cases=len(guard["flags"]),
        sets=len(guard["set_cases"]),
        swaps=[x for x in guard["flags"] if not any(x[:2])][:10],
        set_examples=[
            x for x in guard["set_cases"] if not (x[0] or x[2] or x[5]) and x[3] >= 4 and x[6] == 16
        ],
    )
    gear = get("equipment")
    base = get("stat-builder")
    check(
        sum(len(x[1]) for x in gear["armor_catalog"]) == 1078 and len(gear["armor_mixed"]) == 216,
        "armor",
    )
    check(
        (len(gear["scrolls"]), len(gear["foreign"]["accepted"]), gear["foreign"]["lines"])
        == (1350, 28, 1624),
        "scrolls",
    )
    check(
        base["calls"] == 408
        and base["counts"] == dict(heart=160, all=384, second_weapon=48)
        and [1, 25, 6, 28] in base["defense_controls"],
        "stat checkpoints",
    )
    transfer = [
        r
        for r in gear["passes"]
        if r[0:2] == [1, 0] and r[2] >= 4 and not any(r[3:5]) and r[6:8] == [False, 1]
    ]
    check([x[10][0][0] for x in transfer] == [2670, 2752, 2613, 2613], "scroll overwrite")
    out["stat_assembly"] = dict(
        **take(
            base,
            "scope stats defense_keys defense_curves phase_columns counts cores core_columns calls",
        ),
        defense_checks=len(base["defense_controls"]),
        grade_six=[r for r in base["defense_controls"] if r[1] == 25 and r[2] == 6],
        stages=[x for x in base["samples"] if x[:3] in ([0, 0, 4], [1, 0, 5]) and x[5]],
        equipment=dict(
            **take(gear, "scope armor_vector scroll_columns pass_columns whitelist foreign"),
            pass_examples=transfer,
            armor_batches=len(gear["armor_catalog"]),
            mixed=len(gear["armor_mixed"]),
            scroll_combinations=len(gear["scrolls"]),
            scroll_examples=[x for x in gear["scrolls"] if x[1:6] == [180, 0, 4, 0, 0]],
        ),
    )
    packet = get("attack-packet")
    player = get("player-packet")
    check(
        packet["count"] == 222
        and len(packet["styles"]) == 128
        and len(packet["variations"]) == 200,
        "writer",
    )
    check([r[10] for r in packet["stages"][4:]] == [539, 608, 483, 483], "owner style")
    check(
        [len(player[k]) for k in ("levels", "switches", "roles", "flat", "swap")]
        == [715, 28, 15, 42, 32],
        "roles",
    )
    out["writer"] = dict(
        **take(
            packet,
            "scope auxiliary_bindings options stages stage_columns style_columns scale_columns count locks",
        ),
        style_checks=len(packet["styles"]),
        style_examples=[r for r in packet["styles"] if not (r[4] or r[5]) and r[2] < 3],
        scale_checks=len(packet["variations"]),
        familiarity=[r for r in packet["variations"] if r[0] and r[1] == "fam" and r[4] == 1],
        player=take(
            player,
            "scope role_columns roles switch_columns switches flat_columns flat swap_columns swap",
        ),
    )
    catalog = get("packet-catalog")
    links = get("packet-exceptions")
    response = get("packet-responses")
    for stem, info in (("packet-rows", catalog), ("packet-response-rows", response)):
        check(
            digest((RECORDS / (stem + ".json")).read_bytes()) == info["detail"]["sha256"],
            "row integrity",
        )
    check(
        response["calls"] == 107056
        and catalog["detail"]["sha256"] == response["packet_index_sha256"],
        "profile binding",
    )
    check(
        links["counts"]["with_any"] == 677 and links["counts"]["multiple_inputs"] == 28,
        "exception join",
    )
    r0 = next(r[-1] for r in response["samples"] if r[3:5] == [17168, 0])
    r1 = next(r[-1] for r in response["samples"] if r[3:5] == [25050, 0])
    check(
        [sum(r0[i : i + 2]) for i in range(2, len(r0), 5)]
        == [727, 727, 727, 642, 321, 727, 727, 1522],
        "Kurama",
    )
    check([r1[i] for i in range(2, len(r1), 5)] == [367, 432, 367, 367, 367, 30, 367, 682], "kick")
    out["by_row"] = dict(
        **take(catalog, "scope columns detail counts examples"),
        responses=response,
        exception_index=take(links, "scope counts columns"),
        exceptions=[
            r
            for r in links["rows"]
            if r[:3] in (["common.7", 59, 17168], ["0x6000000fd", 325, 25050])
        ],
    )
    effects = get("stat-effects")
    cats = effects["categories"]
    fam = get("family-bonus")
    check(
        len(effects["rows"]) == 1020 and cats["cases"] == 12880 and len(cats["gates"]) == 120,
        "writes and families",
    )
    check(fam["gates"] == dict(match=960, mismatch=960) and len(fam["hits"]) == 112, "enhancements")
    out["group_expansion"] = dict(
        **take(
            effects,
            "scope probes groups_with_writes regions visits further_observed no_write probe_columns write_columns",
        ),
        examples={
            k: effects["rows"][k]
            for k in (
                "0x8c47",
                "0x8703",
                "0x8459",
                "0x6a7c",
                "0x4329",
                "0x267e",
                "0xae3d",
                "0xb3fe",
            )
        },
        flat=take(cats, "gate_columns gates cases keys observations"),
        held=take(fam, "scope keys key_columns gates chart columns"),
        dual_controls=[r for r in fam["hits"] if r[1] in (-1, 6, 14) and r[0] == 1],
    )
    ag = get("agility")
    check(
        (ag["grid_total"], ag["curve_tests"], len(ag["masks"]), len(ag["complete"]))
        == (56540, 9090, 256, 1152),
        "weight coverage",
    )
    cases = [r for r in ag["complete"] if r[1] == 50 and r[2] >= 4 and r[4] == 50 and r[6] == 3]
    check(
        [int(r[22]) for r in cases if not r[0] and not r[5]] == [783, 872, 785, 899],
        "weight example",
    )
    out["weight_and_agility"] = dict(
        **take(
            ag,
            "scope options red grid grid_total curve_tests curve_columns columns boundary_columns",
        ),
        scores=[
            r for r in ag["boundaries"] if r[1] == 1000 or r[:2] in ([301, 1001], [1502, 1501])
        ],
        curve=[r for r in ag["curves"] if r[4] in (0, 6, 14)],
        masks=len(ag["masks"]),
        hits=len(ag["complete"]),
        examples=cases,
    )
    owned = get("owned-responses")
    check(
        response["calls"] == owned["calls"] == 107056
        and owned["packet_index_sha256"] == response["packet_index_sha256"],
        "ownership extent",
    )
    for k, profile in owned["profiles"].items():
        check(profile == response["profiles"][k], ("profile summaries", k))
        stat = owned["ownership"][k]
        check(
            [
                list(stat[s][x] for x in ("flagged", "changed_hp", "changed_ki", "changed_return"))
                for s in ("direct", "global")
            ]
            == [[234, 228, 144, 0], [4, 4, 0, 0]],
            "ownership changes",
        )
    sample = next(r[-1] for r in owned["samples"] if r[3:5] == [17168, 0])
    check(
        [sum(sample[i : i + 2]) for i in range(2, len(sample), 5)]
        == [538, 538, 538, 474, 237, 538, 538, 1127],
        "derived attributions",
    )
    out["by_row"]["fixed_controls"] = response
    out["by_row"]["responses"] = owned
    path = get("scroll-paths")
    dif = get("path-comparison")
    check(
        dif["contacts"] == 40146 and dif["packet_index_sha256"] == owned["packet_index_sha256"],
        "path binding",
    )
    check(
        path["probes"] == 1008 and len(path["rows"]) == 800 and len(path["life"]) == 30,
        "scroll controls",
    )
    check(
        dif["controls"]["3"]["replacement_hp"] == 232
        and dif["controls"]["4"]["standard_hp"] == 9325,
        "two path effects",
    )
    check(next(r[-1][7:9] for r in dif["samples"] if r[3:5] == [17168, 0]) == [428, 271], "Beast")
    check(
        next(r[-1][12:14] for r in dif["samples"] if r[3:5] == [25050, 0]) == [478, 0], "Ruthless"
    )
    pathrows = [
        r
        for r in path["rows"]
        if r[0] == 1
        and (r[2] in (0, 3, 4) and r[3] == 0 or r[2] == 0 and r[3] in (4, 8, 9) and not r[4])
    ]
    out["scroll_path_hits"] = dict(
        **take(path, "scope paths columns probes options life_columns life"),
        examples=pathrows,
        mixed_contacts=len(path["rows"]),
        motion=dif,
    )
    versatility = get("versatility")
    check(
        versatility["initial_repeat"] == [[0, 624, 1], [1, 650, 1], [1, 650, 1]], "repeat samples"
    )
    ratings = versatility["rows"]
    check(
        versatility["pairs"]["decisions"] == 9072
        and len(ratings) == 160
        and len(versatility["time"]) == 18
        and len(versatility["gates"]["cases"]) == 96,
        "progression controls",
    )
    check(
        [r[16] for r in ratings if r[0] and r[1] and r[3] == 9] == [886, 484, 1064, 484],
        "Versatility branches",
    )
    out["versatility"] = dict(
        **take(
            versatility,
            "scope sources cost_sources skills pairs columns clock_fields clock_examples time_fields time order_fields ordered initial_repeat",
        ),
        dispatch=take(
            versatility["gates"],
            "secondary_inputs accepted_without_primary primary_with_zero_secondary columns",
        ),
        gates=len(versatility["gates"]["cases"]),
        gate_examples=[
            r
            for r in versatility["gates"]["cases"]
            if r[2] == 200 and r[3:5] in (["0x60c7", "0x454c"], ["0x0", "0x60c7"], ["0x0", "0x28e"])
        ],
        contacts=len(ratings),
        rows=[r for r in ratings if (r[0] and r[1] and not r[4]) or r[3] in (0, 1, 9)],
    )
    gear = get("generation-candidates")
    joined = get("coexistence")
    check(
        joined["input_digest"] == digest((RECORDS / "generation-candidates.json").read_bytes()),
        "projection binding",
    )
    check(
        gear["version"] == "3.1.1.0"
        and [r["grace"] for r in gear["scrolls"]] == [52840, 52840, None, None],
        "painting",
    )
    check(
        (len(joined["observations"]), len(joined["structural"])) == (72, 16), "joint set coverage"
    )
    o = joined["observations"]
    check(
        [r[-1] for r in o if r[:2] == [False, 1] and r[2] in (None, 15) and r[3] is None]
        == [1930, 1133, 1609],
        "joint witnesses",
    )
    out["joint_sets"] = dict(
        **take(joined, "scope input_digest slots profile skills columns observations structural"),
        generation_context=gear["generation_context_digest"],
        test_scope=gear["scope"],
        preview=gear["scrolls"],
        equipment_fields="item matches empty seed digest".split(),
        candidates=[
            [
                hex(a["request"]["item_id"]),
                a["result"]["matches"],
                a["result"]["empty"],
                *(
                    [a["result"]["outcomes"][0][k] for k in ("seed", "candidate_digest")]
                    if a["result"]["outcomes"]
                    else [None, None]
                ),
            ]
            for a in gear["previous"]
        ],
        normalized_painting=gear["normalized"],
        parameter_digest=gear["parameter_digest"],
        fourth=[
            [
                hex(a["request"]["item_id"]),
                a["result"]["matches"],
                a["result"]["empty"],
                a["result"]["outcomes"][0]["seed"] if a["result"]["outcomes"] else None,
            ]
            for a in gear["equipment"]
        ],
    )
    skills = get("passive-skills")
    mystic = get("mystic")
    check(
        (skills["direct"], len(skills["rows"]), len(skills["controls"])) == (40494, 1191, 36),
        "passive coverage",
    )
    check(
        skills["with_groups"] == {"0": 71, "1": 227} and skills["link"]["book"] == "0x959d",
        "passive join",
    )
    selected = [r[:10] for r in skills["rows"] if r[3] == 1 and int(r[5], 16) & 1]
    check(len(selected) == 36 and sum(bool(r[9]) for r in selected) == 28, "primary exclusion")
    check(len(mystic["matrix"]) == 320 and sum(r[6] for r in mystic["matrix"]) == 48, "dyad matrix")
    check(
        len(mystic["rear"]) == 36 and [r[13] for r in mystic["rear"] if r[8]] == [1206] * 4, "rear"
    )
    out["passive_skills"] = dict(
        **take(
            skills,
            "scope level_count direct kinds with_groups branch_counts link history_columns controls",
        ),
        columns=skills["source_columns"][:10],
        examples=selected
        + [r[:10] for r in skills["rows"] if r[0] in ("0x8781", "0xee7f", "0xb942")],
    )
    out["mystic"] = dict(
        **take(mystic, "scope primary_fields primary matrix_fields rear_fields rear_rate rear"),
        matrix_count=len(mystic["matrix"]),
        passed=[r for r in mystic["matrix"] if r[6]],
        denied_sword=[r for r in mystic["matrix"] if not r[6] and not r[0]],
    )
    books = get("skill-books")
    dispatch = get("reward-dispatch")
    volumes = get("volume-records")
    check(
        books["count"]
        == {"indexed": 345, "reward": 312, "referenced": 179, "map": 138, "enemy": 36, "first": 5},
        "placement coverage",
    )
    check(
        books["controls"]
        == {"map": 66, "mission_rows": 79, "missions": 37, "enemies": 3, "reward_items": 158},
        "placement controls",
    )
    check(sum(r["checked"] for r in dispatch["tables"]) == 18768, "slot coverage")
    check(
        len(volumes["records"]) == 340
        and len(volumes["controls"]) == 24
        and volumes["modes"] == list(range(6)),
        "item controls",
    )
    direct = {
        (x["ordinal"], x["row"], x["slot"], x["group"], v["item"], x["count"])
        for v in books["rows"]
        for x in v["outcomes"]
    }
    check(
        direct == {tuple(v[:6]) for v in volumes["records"]} and len(direct) == 340,
        "materialized references",
    )
    witness = next(v for v in books["rows"] if v["item"] == "0x959d")
    check(witness["outcomes"][0]["references"][0]["object"] == 81224, "placement")
    out["skill_volumes"] = dict(
        **take(
            books,
            "scope count controls control_catalog excluded map_count members active_groups relation_counts mission_fields",
        ),
        witness=witness,
        mission=books["missions"][36],
        raw_controls=dispatch,
        construction=take(volumes, "scope columns modes table_sha256 rva controls"),
        examples=[x for x in volumes["records"] if x[4] == "0x959d"],
        records=len(direct),
    )
    gen = get("generation-candidates")
    worn = get("wear")
    replay = get("equip-replay")
    check(
        gen["version"] == "3.1.1.0" and len(gen["equipment"]) == len(gen["previous"]) == 33,
        "generation version",
    )
    scans = sum(x["result"]["seeds"] for x in gen["equipment"] + gen["previous"])
    check(scans == 4325376 and len(worn["profiles"]) == len(replay["reports"]) == 2, "roll domains")
    tests = []
    for w, report in zip(worn["profiles"], replay["reports"]):
        check(
            report["profile"] == w["name"]
            and report["blank_second_style"]
            and report["deterministic"],
            "synthetic state",
        )
        check(
            report["revision"] == 0x03010001
            and report["selected_sha256"] == w["payload"] == report["projection"],
            "loadout identity",
        )
        check(
            len(report["rejections"]) == 8 and len(report["worn"]) == len(w["slots"]) == 11,
            "eligibility",
        )
        check(
            report["seeds"] == [s["seed"] for s in w["slots"]]
            and [[x, z] for x, _, z in report["worn"]]
            == [[s["slot"], int(s["item"], 16)] for s in w["slots"]],
            "readback positions",
        )
        tests.append(
            dict(
                **take(w, "name minimum component_tests payload"),
                slots=[take(z, "slot seed item zh en source_hash") for z in w["slots"]],
                cases=[take(z, "held mode input grant core mixed") for z in w["trials"]],
            )
        )
    check(sum(len(q["mixed"]) for x in tests for q in x["cases"]) == 260, "loadout comparisons")
    out["ng4_loadout"] = dict(
        binding=take(gen, "version generation_context_digest parameter_digest scope"),
        scans=scans,
        **take(worn, "scope recipient payload_order"),
        profiles=tests,
        replay=replay,
    )
    arts = get("arts-state")
    values = get("arts-stats")
    hits = get("arts-contacts")
    check(
        len(values["rows"]) == 999 and all(row[1] == 642 for row in values["rows"][199:]),
        "skill plateau",
    )
    check([t[0] for t in values["rows"] if abs(t[3] - 0.344) < 5e-7] == [88], "historical witness")
    check(
        arts["weights"]["counts"] == {"1": 1173, "0": 17, "2": 1}
        and arts["weights"]["eligible"] == 488,
        "direct rules",
    )
    check(
        len(arts["controls"]) == 30 and sum(t[6] for t in arts["controls"]) == 3, "activation cases"
    )
    check(
        len(arts["clock"]) == 6
        and all(
            t["match"] == [[1, 0, False, True, 0, 1], [0, 1, True, False, 1, 0]]
            for t in arts["clock"]
        ),
        "release boundary",
    )
    out["arts_proficiency"] = dict(
        **take(arts, "scope timers parameters ticks filter activation controls clock pairs"),
        weights=take(arts["weights"], "columns counts eligible controls"),
        examples=[
            t
            for t in arts["weights"]["rows"]
            if t[0] in ("0x91b3", "0x44ac", "0x60c7", "0x454c", "0xfa29", "0xa4c3")
        ],
        curve=take(values, "scope abscissae columns"),
        points=[t for t in values["rows"] if t[0] in (1, 50, 88, 100, 129, 130, 199, 200, 999)],
    )

    def art_hit(row):
        p = row["packet"]
        return [
            row["index"],
            row["hit"],
            row["skill"],
            p["input"],
            len(row["keys"]),
            sum(r[2] for r in row["keys"]),
            p["art"],
            p["before"][0],
            p["after"][0],
            p["before"][-1],
            p["value"][:3],
            row["requested"],
        ]

    result = [
        (
            e["markers"],
            e["core"],
            e["passive"],
            e["secret"],
            e["projection"],
            [art_hit(t) for t in e["sequence"]],
        )
        for e in hits["comparisons"]
    ]
    check(
        result[0][4] == tests[1]["payload"]
        and len(result) == 16
        and result[0][-1][-1][10] == [18489, 3959, 22448],
        "long comparison",
    )
    check(
        len(hits["fresh"]) == 28
        and hits["total"] == 290
        and [r["arts"]["value"][2] for r in hits["depth"]] == [7021] * 3 + [7493, 8440, 8440],
        "thresholds",
    )
    check(
        [hits["routes"][d][0][-1]["packet"]["value"][2] for d in ("forward", "reverse")]
        == [11595, 12212],
        "order cases",
    )
    check((hits["followups"]["tests"], len(hits["followups"]["rows"])) == (8438, 109), "follow-ups")
    out["atago_contacts"] = dict(
        **take(hits, "scope resource order total"),
        edge_tests=hits["followups"]["tests"],
        edge_records=len(hits["followups"]["rows"]),
        edges=[v for v in hits["followups"]["rows"] if v[0] in ("0x454c", "0x60c7")],
        sequence_columns=["markers", "core", "passive", "secret", "payload", "steps"],
        step_columns=[
            "parameter",
            "local_hit",
            "skill",
            "attack",
            "entries",
            "weight",
            "packet_178",
            "before",
            "after",
            "factor",
            "hp_channels",
            "release_request",
        ],
        sequences=result,
        paths={
            n: [[art_hit(t) for t in seq] for seq in seqs] for n, seqs in hits["routes"].items()
        },
        depth=[
            [r["markers"], r["ordinary"]["value"][:3], r["arts"]["value"][:3], r["arts"]["pools"]]
            for r in hits["depth"]
        ],
        fresh=[[r["markers"], r["initial_meter"], art_hit(r)] for r in hits["fresh"]],
    )
    loc = get("encounters")
    lev = get("encounter-levels")
    ctxt = get("level-context")
    npc = get("enemy-builder")
    inc = get("level-breaks")
    vp = get("vitals")
    pscope = get("site-profile-scope")
    pop = get("population")["categories"]

    def indexed_rows(name, binding):
        raw = (RECORDS / (name + ".json")).read_bytes()
        check(binding == dict(bytes=len(raw), sha256=digest(raw)), (name, "binding"))
        rows = json.loads(raw)
        index = {tuple(x[:2]): x for x in rows}
        check(len(rows) == len(index), (name, "keys"))
        return index

    sites = indexed_rows("placement-levels", lev["binding"])
    stats = indexed_rows("encounter-stats", inc["site_binding"])
    prof = indexed_rows("site-profiles", pscope["binding"])
    check(
        len(sites) == 9018 and set(prof) == set(stats) <= set(sites) and len(stats) == 8657,
        "placement coverage",
    )
    check(
        sum(x[5] is not None for x in sites.values()) == 8658 and lev["bounds"]["checks"] == 51948,
        "levels",
    )
    check(inc["counts"]["adjustable"] == 7848 and len(vp["values"]) == 264, "level vs Stone")
    check(
        all(sites[p][2] == v[2] == prof[p][2] and sites[p][5] == v[4] for p, v in stats.items()),
        "site identity",
    )
    check(sum(1 for x in prof.values() if x[6]) == 59, "requested status")
    check(
        sum(1 for x in prof.values() if x[7][0] != x[8][0] and x[7][1] != x[8][1]) == 8561,
        "paired changes",
    )
    check(
        vp["lookups"] == 3456 and vp["logical_to_physical"] == [1, 3, 4, 2, *range(5, 73)],
        "Stone reader",
    )
    paths = {}
    for row in vp["values"]:
        i, k, j, m, lv, delta, g = row[:7]
        if delta:
            continue
        v = prof[i, k]
        check(
            stats[i, k][3] == j
            and sites[i, k][5][3] == lv
            and v[3] == (4 if (i, k) == (34, 9) else 2),
            "sample identity",
        )
        if g in (None, 9):
            check(
                v[7 if g is None else 8] == row[13][:2] + row[11][2:4],
                ("sample endpoints", i, k, g),
            )
        paths[i, k, g] = row
    check(len(paths) == 66, "paired samples")
    diffs = []
    for g in [None, *range(10)]:
        a, b, d = [paths[i, k, g] for i, k in ((820, 16), (1186, 38), (1186, 219))]
        check(b[2:] == d[2:] and a[2] == b[2] and a[4] == b[4], "matched sites")
        diffs.append([g, *a[13][:2], *b[13][:2], b[13][0] - a[13][0]])
    check([diffs[i][-1] for i in (5, 6, 10)] == [2452, -31, -6861], "reversal")
    out["encounter_levels"] = dict(
        **take(loc, "scope counts"),
        placement=take(lev, "counts bounds binding grids grid_fields corrected examples"),
        profile=take(
            ctxt,
            "scope labels implicit_checks fixed_missions stage_columns stage_checks samples sample_columns",
        ),
        name_coverage=take(pop, "named dummy missing class23"),
    )
    out["enemy_stats"] = dict(
        builder=take(
            npc,
            "scope columns stage_level raw_slots tables level_hash coverage exceptions examples",
        ),
        increments=take(
            inc,
            "scope columns site_binding counts jump_sites jumps active_deltas levels level_columns curve",
        ),
    )
    out["stone_and_vitals"] = dict(
        **take(
            vp,
            "scope logical_to_physical lookups marker_tests suppressed_in columns placement_fields flag_fields limits_fields factor_fields outgoing_inputs stone_columns stone_rows",
        ),
        sweep=pscope,
        sample_sites=[prof[key] for key in sorted(prof) if (key[0], key[1], None) in paths],
        comparisons=[
            p
            for p in vp["values"]
            if p[5] == 0
            and p[6] in (None, 0, 4, 5, 9)
            and (p[0], p[1]) in ((820, 16), (1186, 38), (1440, 105))
        ],
        paired_columns="grade first_hp first_ki second_hp second_ki second_minus_first_hp".split(),
        paired=diffs,
    )
    cost = get("resource-spend")
    timed = get("periodic")
    armed = get("tick-sources")
    paid = get("tick-spend")
    resist = get("resistance-setup")
    check([len(cost[k]) for k in ("hp", "ki")] == [720, 1800], "resource controls")
    check(
        [len(timed[k]) for k in ("values", "modifiers")] == [66, 96] and len(armed["values"]) == 3,
        "tick terms",
    )
    check(
        [len(paid[k]) for k in ("rows", "controls", "group_trials")] == [198, 48, 48]
        and len(resist["rows"]) == 594,
        "tick and buildup",
    )
    check([r[9] for r in paid["group_trials"][-3:]] == [163, 351, 936], "receiver groups")
    check(
        [r[-1][1][-1] for r in timed["values"] if r[:2] in ([820, 16], [1186, 38]) and r[4] == 5]
        == [585, 451],
        "placement poison",
    )
    check(
        list(atlas["localization"].values()) == [250, 250, 246, 246], "localized status references"
    )
    out["periodic"] = dict(
        **take(
            timed, "scope term_fields terms timer timer_fields columns tick_fields modifier_columns"
        ),
        sites=[
            v
            for v in timed["values"]
            if v[:2] in ([820, 16], [1186, 38], [1440, 105]) and v[4] in (None, 0, 3, 5, 9)
        ],
        modifier_examples=[
            v for v in timed["modifiers"] if v[:7] == [820, 16, 5, 0.15, 1.5, 0.25, 0.2]
        ],
        activation=armed,
        resistance=dict(
            **take(resist, "scope columns"),
            count=len(resist["rows"]),
            examples=[
                v for v in resist["rows"] if v[:2] in ([820, 16], [1440, 105]) and v[2] in (None, 9)
            ],
        ),
    )
    out["debits"] = dict(
        **take(cost, "scope hp_columns ki_columns"),
        hp_count=len(cost["hp"]),
        ki_count=len(cost["ki"]),
        hp_cases=[
            v for v in cost["hp"] if v[1:5] == [10, 0, 1.0, 10] or v[1:5] == [900, 100, 0.75, 50]
        ],
        ki_cases=[
            v
            for v in cost["ki"]
            if v[0] == 60
            and v[2] in (80, 5000)
            and not v[3]
            and v[4] in (0, 20, 70)
            and not v[5]
            and (v[2] == 80 or not v[4])
        ],
        periodic=dict(
            **take(paid, "scope prefix columns limits boundary_site group_prefix"),
            full_hp_count=len(paid["rows"]),
            ten_hp=[v for v in paid["controls"] if v[0] == "Poison" and v[1] == 10],
            groups=[v for v in paid["group_trials"] if not v[3] or all(v[:4])],
        ),
    )
    program = get("projectile-programs")
    shots = get("shot-program")
    commands = get("shot-commands")
    bridge = get("shot-bridge")
    swap = get("spell-swap")
    familiar = get("familiar-program")
    cast = get("familiar-cast")
    slots = get("familiar-status")
    drains = get("familiar-trigger")
    check(
        [program["linked"][k] for k in ("members", "add_sites", "immediate_adds")]
        == [308, 663, 661],
        "linked add calls",
    )
    check(
        [r[8] for r in shots["rows"]]
        == [519, 520, 522, 521, None, 396, 397, 398, None, 400, 17, 17, 53, 54],
        "projectile targets",
    )
    check(
        [len(v["rows"]) for v in (commands, bridge, swap, familiar, cast, drains)]
        == [24, 24, 7, 24, 8, 320],
        "projectile exercises",
    )
    check(
        [len(bridge["water"]), len(cast["timers"]), len(slots["slots"]), len(drains["activation"])]
        == [14, 180, 160, 16],
        "status exercises",
    )
    check(
        [drains["actions"], len(drains["pairs"]), drains["no_direct"], len(drains["no_bit"])]
        == [366, 8, 15, 1],
        "familiar references",
    )
    check(
        bridge["water"]["no-key"][-1][-1][:3] == [0, 862, 862]
        and bridge["unlinked_melee_control"][-1][-1][:3] == [250, 0, 250],
        "receiver link",
    )
    check(
        [r[-1] for r in swap["rows"][0][-1]] == [1187, 1133, 1135, 1187, 1133, 1135, 1135],
        "slot-order reversal",
    )
    out["projectiles"] = dict(
        programs=program,
        shots=shots,
        commands=commands,
        construction=bridge,
        permutations=swap,
        familiars=familiar,
        cast=dict(**take(cast, "scope columns rows timer_columns"), timers=len(cast["timers"])),
        occupancy=dict(
            **take(slots, "scope source_columns sources attempts_by_prior slot_columns"),
            trials=len(slots["slots"]),
        ),
        trigger=dict(
            **take(
                drains,
                "scope definitions activation actions no_direct no_bit pairs columns step drain",
            ),
            trials=len(drains["rows"]),
            all_active=drains["rows"][-10:],
        ),
    )
    sc = get("scenario-summary")
    ix = RECORDS / "scenario-index.json"
    check(
        digest(ix.read_bytes()) == sc["seal"]["sha256"]
        and ix.stat().st_size == sc["seal"]["bytes"],
        "scene index integrity",
    )
    check(
        sc["controls"]["contracts"] == 144
        and sc["counts"]["templates"] == 591
        and sum(sc["modes"].values()) == 144,
        "scene references",
    )
    out["historical_scenarios"] = sc
    kd = get("ki-debit")
    kc = get("ki-cost")
    ca = get("ki-cast")
    kr = get("ki-routes")
    wr = get("water-replay")
    check(
        [kd["schedules"], kd["steps"], kc["tests"], ca["total_gate_trials"]]
        == [384, 2304, 1980, 765],
        "payment audits",
    )
    check(
        [len(kr["end"]), len(kr["pending"]), len(wr["trials"])] == [324, 54, 24], "routing audits"
    )
    check(
        [v[4][0][-1] for v in kc["polarity"]] == [190.0, 190.0, 166.25, 166.25, 166.25],
        "status polarity",
    )
    check(
        wr["counts"] == [36, 40, 38, 44] and [v[2] for v in wr["edges"]] == [4, 4, 6, 6, 8],
        "water phases",
    )
    check(wr["divergence"][0][-1] == 1 and len(wr["divergence"]) == 1, "separate terminal rounding")
    out["ki_actions"] = dict(
        debit=kd,
        cost={k: v for k, v in kc.items() if k != "grid"},
        gate={k: v for k, v in ca.items() if k not in ("references", "paid")},
        routes=dict(
            **take(
                kr,
                "scope stages requests end_columns choice_fields pending_columns stage_columns clock_columns",
            ),
            decisions=len(kr["end"]),
            checks=len(kr["pending"]),
            last_pending=kr["pending"][-6:],
            examples=[
                v for v in kr["end"] if v[1] in (-1.0, 1.0) and v[2] and v[3] in (0, 1) and v[4]
            ],
        ),
        replay=wr,
    )
    wl = get("water-loadout")
    comp = []
    for i, row in enumerate(wl["rows"]):
        check(
            row["stats"][1] == 1149 and row["stats"][4] == 2739, "identical starting Ki and weapon"
        )
        hits = []
        for c in row["cases"]:
            r = c["result"]
            check(r["contacts"] == len(r["packets"]) == len(r["steps"]) * 2, "full contact ledger")
            check(sum(t[12][2] for t in r["packets"]) == r["sums"][2], "damage sum")
            hits.append(
                [
                    c["mode"],
                    c["common"],
                    r["steps"][0][3],
                    r["contacts"],
                    r["sums"][2],
                    r["steps"][-1][10],
                ]
            )
        check(
            [x[3] for x in hits] == ([48, 6, 6, 48, 42] if i == 0 else [42, 6, 6, 42, 48]),
            "paid route control",
        )
        check(
            [x[4] for x in hits]
            == ([26757, 3044, 4368, 22965, 23463] if i == 0 else [19224, 2491, 3338, 16557, 21924]),
            "water score",
        )
        comp.append(
            dict(
                **take(row, "name sha256 stats groups"),
                trials=hits,
                opening=row["cases"][0]["result"]["packets"][:8],
            )
        )
    out["water_loadouts"] = dict(
        **take(wl, "scope stats panel packets totals"),
        columns="mode common opening_cost contacts hp_channel signed_balance".split(),
        profiles=comp,
    )
    rp = get("owned-replay")
    unique = {r[4] for r in rp["rows"]}
    check(
        len(rp["rows"]) == len({r[6] for r in rp["rows"]}) == 384 and len(unique) == 192,
        "ownership matrix",
    )
    check(
        len({tuple(r[3][11:12] + r[3][-6:]) for r in rp["rows"]}) == 1
        and len({r[2] for r in rp["baseline"]}) == 1,
        "off page and Yin",
    )
    out["owned_replay"] = dict(
        **take(
            rp, "scope source_sha256 attributes tables baseline_columns baseline negative columns"
        ),
        combinations=len(rp["rows"]),
        distinct_bytes=len(unique),
        examples=rp["rows"][:3] + rp["rows"][-3:],
    )
    ga = get("spirit-attack")
    normal = ga["baseline"]
    check(len(ga["matrix"]) == 126 and len({x[8] for x in ga["matrix"]}) == 96, "local spirit grid")
    check(all(v[8] == sum(v[5:8]) for v in ga["matrix"]), "guardian formula")
    check([normal[0][8], normal[3], normal[4]] == [171, 4339, 67], "guardian baseline")
    check([v[0][8] for v in ga["cases"]] == [146, 146, 190, 171, 153, 178], "spirit controls")
    check([v[3] for v in ga["cases"]] == [4339, 4295, 4339, 4339, 4307, 4347], "melee controls")
    out["separate_spirit_attack"] = dict(
        **take(ga, "scope curve columns baseline cases example_columns"),
        matrix_cases=len(ga["matrix"]),
    )
    cal = get("training-targets")
    for j, c in enumerate(cal["cases"]):
        match = c["levels"][1]
        check(
            match["resolved"] == 565
            and match["template"] == [601, 257][j]
            and c["unforced"]["resolved"] == 1,
            "calibration",
        )
        check(
            match["base"][-1] == 97 + c["previous"]["base"][-1] and len(c["changed_fields"]) == 1,
            "historical drift",
        )
    out["target_calibration"] = cal
    recv = get("received")
    check(len(recv["rows"]) == 8 and all(len(a[1]) == 4 for a in recv["rows"]), "spell grid")
    cross = [[e[3][2] for e in a[1]] for a in recv["rows"]]
    check(cross[2:4] == [[681, 681, 68, 681], [681, 68, 681, 681]], "different variants")
    check(
        cross[4] == cross[5] == [1570, 0, 682, 682] and 141 < recv["rows"][4][1][1][3][3] < 142,
        "zero hit",
    )
    out["variant_spells"] = dict(
        scope=recv["scope"],
        columns="placement descriptor base fire_water_wind_lightning".split(),
        comparison=[
            [x["loc"], x["template"], x["base"], y] for (x, _), y in zip(recv["rows"], cross)
        ],
        zero=recv["rows"][4][1][1],
    )
    sett = get("settlement")
    for i, (loc, samples) in enumerate(sett["rows"]):
        check(loc == [741, [4, 0][i]] and len(samples) == 6, "receiver scenarios")
        check(
            [sum(r["damage"]) for _, r in samples[:2]] == [[3761, 3852], [3721, 3816]][i],
            "defense alone",
        )
        check(
            [r["damage"][0] for _, r in samples[-3:]] == [[753, 839, 753], [745, 830, 745]][i],
            "one resource short",
        )
        for _, r in samples:
            check(
                all(a[6:] == b[:3] for a, b in zip(r["pool"], r["pool"][1:])), "resource continuity"
            )
    out["receiver_settlement"] = sett
    pts = get("point-budget")
    check(
        [len(pts[k]) for k in ("caps", "refunds", "purchases", "extra_prices", "extra")]
        == [256, 756, 567, 40, 240],
        "point coverage",
    )
    check(
        pts["examples"] == [[5, 2, [33, 5]], [6, 1, [34, 6]], [7, 0, [35, 7]]], "independent minima"
    )
    reset = get("reset-points")
    check(reset["fees"]["cases"][-1] == [750, 10625000000, 1108347262400], "fee table")
    check(
        len(reset["selection"]) == 7
        and len(reset["respec"]) == 26
        and len(reset["purchases"]) == 144,
        "reset bounds",
    )
    check(
        [sum(x[2][i] == 6 for x in reset["award"]) for i in (3, 4)] == [32, 26], "one initial point"
    )
    check(all(sum(g) == sum(f) + lv - 1 for _, lv, f, g, _ in reset["respec"]), "sum conservation")
    out["point_budget"] = dict(
        lookup=pts["caps"][:7],
        source=reset["fees"],
        examples=pts["examples"],
        allocation_cases=reset["respec"][-2:],
        selection=reset["selection"],
        fee_cases=len(reset["purchases"]),
        controls={k: len(pts[k]) for k in ("refunds", "purchases", "extra_prices", "extra")},
    )
    extra = get("extra-points")
    check(
        extra["collection"] == [1998, 1992, 1982, 1982] and len(extra["rows"]) == 17,
        "group breakpoints",
    )
    end = get("endgame-points")
    for i, rs in enumerate(end["rows"]):
        check(
            len(rs) == 8 and sum(end["points"][i][3]) == 785 and all(r[1][7] == 56 for r in rs),
            "750",
        )
        check(
            [rs[j][1][-1] for j in (0, 5, 6, 7)]
            == [[45193, 48197, 48197, 48199], [44798, 47827, 47827, 47827]][i],
            "terminal attack gain",
        )
    out["extra_allocation"] = dict(
        thresholds=extra["thresholds"], trigger_counts=extra["collection"], endgame=end
    )
    wire = get("snapshot-wire")
    check(
        len(wire["fields"]) == 15 and len(wire["nested"]) == 6 and len(wire["cases"]) == 4,
        "field count",
    )
    check(
        [q["case"][0] for q in wire["cases"]] == [0, 1, 3, 128]
        and all(
            x["sizes"] == [32, 32, 12, 4, 1, 12, 8580, 2, 4, 4, 4, 4, 4, 4, 1]
            for x in wire["cases"]
        ),
        "nested profile",
    )
    out["profile_fields"] = wire
    more = get("snapshot-more")
    skills = get("snapshot-skills")
    selections = get("snapshot-selectors")
    check(
        [v["n"] for v in more["cases"]] == [0, 3, 200, 201]
        and len(more["simple"]) == 5
        and len(more["nested"]) == 3,
        "supplementary profile",
    )
    check(
        more["cases"][0]["sizes"][0][1] == 8604 and skills["unused"] == [0, 0, 1, 1, 0, 0],
        "defaults",
    )
    check(
        skills["rows"][2][1] == skills["rows"][3][1]
        and selections["comparisons"] == 384
        and selections["distinct"] == 192,
        "complete selectors",
    )
    out["profile_supplement"] = dict(nested=more, skills=skills, selectors=selections)
    ranks = get("ranking")
    stock = {}
    check(ranks["inputs"] == digest((RECORDS / "owned-replay.json").read_bytes()), "editor receipt")
    for name, n in (("stock-control", 0), ("stock-scores", 372)):
        stats = ranks["rows"][name]
        data = get(name)
        check(stats["source"] == digest((RECORDS / (name + ".json")).read_bytes()), "score receipt")
        check(
            (stats["combinations"], stats["contacts"], stats["hp_floor"]["eligible"])
            == (384, 18768, n),
            "finite stock",
        )
        check(
            all(r[:4] == s[:3] + [s[4]] for r, s in zip(data["rows"], rp["rows"])), "editor choices"
        )
        stock[name] = dict(
            **take(stats, "source distinct_sequences contacts bins hp_floor roster"),
            best={k: take(v, "best top ties") for k, v in stats["score"].items() if k != "attack"},
            caps=[
                [c["min_defense"], c["eligible"], c["best"], c["ties"]]
                for c in stats["defense_frontier"]
            ],
        )
    out["inventory_ranking"] = dict(columns=ranks["columns"], rows=stock)
    overall = get("compare-stock")
    check(
        overall["source"] == digest((RECORDS / "overall-contacts.json").read_bytes()),
        "comparison receipt",
    )
    check(
        overall["winning_masks"] == [0, 27, 31]
        and overall["sweep"] == 5151
        and not overall["missing_best_ties"],
        "positive searches",
    )
    check(
        overall["control"]["complete_case"]["exact"]
        > overall["control"]["complete_case"]["shortlist"],
        "negative search",
    )
    out["three_objectives"] = overall
    budget = get("snapshot-budget")
    prices = get("skill-budget")
    check(
        len(budget["rows"]) == 5 and all([a[1] for a in r] == [372, 8412] for r in budget["rows"]),
        "budget payloads",
    )
    check(prices["prices"] == 8330 and len(prices["examples"]) == 6, "selected cost rules")
    out["profile_supplement"]["budget"] = budget
    out["skill_balance"] = dict(
        **take(prices, "counts examples prices scope"),
        source=digest((RECORDS / "skill-budget.json").read_bytes()),
    )
    coats = get("coating")
    direct = get("coating-contact")
    check(len(coats["exchanges"]) == 9 and len(coats["rows"]) == 64, "coating commands")
    check(
        [q["accepted"] for q in direct["tests"]] == [151] * 8
        and [q["negative"] for q in direct["tests"]] == [18] * 4 + [4] * 4,
        "coating admission",
    )
    bare = get("scene-direct")["rows"]
    selected = {}
    for name, scores in direct["rows"].items():
        for i, row in enumerate(scores):
            check(
                row[0] == i and sum(h[-1] for h in row[-1]) == row[5] - bare[name]["subtotal"],
                "matched direct deltas",
            )
        if name in (
            "katana-light",
            "samurai-katana-high-crescent-moon",
            "katana-mid-tsubame-gaeshi-water",
            "ninja-shield-spear-kick-flash",
        ):
            selected[name] = dict(uncoated=bare[name]["subtotal"], rows=[scores[1], scores[5]])
    check(
        [selected[n]["rows"][1][5] for n in ("katana-light", "samurai-katana-high-crescent-moon")]
        == [815, 4912],
        "water controls",
    )
    out["temporary_element"] = dict(
        commands=coats,
        **take(direct, "scope columns hit_columns donors supplies tests"),
        examples=selected,
        source=digest((RECORDS / "coating-contact.json").read_bytes()),
    )
    limits = get("gear-filters")
    check(
        len(limits["owned"]) == 384
        and len(limits["varied"]) == 72
        and limits["classifications"] == 4012,
        "classifier tests",
    )
    check([r[1] for r in limits["thresholds"]] == [320, 260, 130, 85, 75, 25], "grade options")
    gold = {tuple(s[:3]): s[15] for s in get("stock-scores")["rows"]}
    check(
        all(gold[tuple(r[:3])] == r[-1] and r[3:8] == [202, 50, 0, 2, 2] for r in limits["owned"]),
        "gear scores",
    )
    out["gear_filters"] = {k: v for k, v in limits.items() if k != "owned"}
    out["gear_filters"].update(
        owned_count=len(gold), source=digest((RECORDS / "gear-filters.json").read_bytes())
    )
    events = get("event-sources")
    gear = get("event-gear")
    cond = get("event-trigger")
    life = get("critical-life")
    check(
        len(life["rows"]) == 128
        and len(life["thresholds"]) == 205
        and [r[-1] for r in life["sample"]] == [681, 545, 812, 650],
        "critical boundaries",
    )
    out["critical_life"] = dict(
        **take(life, "scope threshold_columns columns sample"),
        checks=[205, 128],
        source=digest((RECORDS / "critical-life.json").read_bytes()),
    )
    check(
        [len(events[n]) for n in ["events", "tiers", "skill_fields", "guardian_lines"]]
        == [30, 24, 4, 10],
        "event links",
    )
    rebuilds = {r[-1]: r for r in gear["rows"]}
    check(
        len(rebuilds) == 320 and len(gear["items"]) == 14 and len(cond["rows"]) == 39,
        "event rebuilds",
    )
    for row in cond["rows"]:
        check(rebuilds[row[2]][:2] == [row[0], row[3]], "selected event actor")
    check(
        [r[-1][-1] for r in cond["rows"] if r[1] in (0, 1, 2, 3, 4, 5, 6, 7, 8, 16, 17)]
        == [
            550,
            605,
            633,
            633,
            633,
            583,
            666,
            550,
            605,
            550,
            550,
            489,
            538,
            563,
            563,
            563,
            518,
            592,
            489,
            538,
            489,
            489,
        ],
        "handler receipts",
    )
    out["event_rebuild"] = dict(
        lookup=events,
        equipment=take(gear, "scope items item_columns columns"),
        subset_count=len(rebuilds),
        subset_sha256=digest((RECORDS / "event-gear.json").read_bytes()),
        events=cond,
    )
    consume = get("change-consumption")
    check(
        len(consume["rows"]) == 70 and sum(r[7] for r in consume["rows"]) == 10, "one-use test grid"
    )
    check(
        [(r[4][2], r[-1][2]) for r in consume["rows"] if r[2] and r[3]] == [(583, 550), (518, 489)],
        "unchanged one-use cases",
    )
    out["change_consumption"] = consume

    def stamp(stem):
        return digest((RECORDS / (stem + ".json")).read_bytes())

    scene = get("selector-controls")
    hits = get("scene-direct")
    shots = get("scene-shots")
    held = get("held-scores")
    balances = get("sustain-runs")
    routes = get("held-routes")
    committed = get("held-commit")
    check(
        (len(scene["rows"]), scene["classes"], sum(scene["fixed"].values())) == (144, 15, 171),
        "selector controls",
    )
    check(
        len(shots["rows"]) == 70 and len(shots["links"]) == 16 and hits["tally"]["local"] == 155,
        "fixed contacts",
    )
    check(
        sum(row["count"] for row in balances["rows"].values()) == 2031
        and all(row["observed"] == row["replayed"] for row in balances["rows"].values()),
        "admitted legacy replay",
    )
    check(
        sum(len(t) for t in routes["traces"].values()) == 192
        and len(committed["direct"] + committed["timing"]) == 61,
        "held exits",
    )
    controls = {k: [v["weapon"], v["contact_count"], v["total"]] for k, v in scene["rows"].items()}
    check(
        sum(len(row["full"]["contacts"]) for row in held["rows"].values()) == 254
        and held["repeated_in_reverse"] == 11,
        "full-start contacts",
    )
    out["neutral_controls"] = dict(
        **take(scene, "scope counts fixed classes"),
        selectors=controls,
        selector_columns=["weapon", "contacts", "total"],
        held={
            k: [
                r["full"]["debits"],
                len(r["full"]["contacts"]),
                r["full"]["total"],
                len(r["last"]["contacts"]),
                r["last"]["total"],
            ]
            for k, r in held["rows"].items()
        },
        held_columns="debits full_contacts full_total last_contacts last_total".split(),
        added=get("scene-contact"),
        flights=take(shots, "scope families family_columns links modes columns input_columns"),
        raw_flights=shots["rows"][::14],
        row_sha256={
            k: stamp(k)
            for k in (
                "selector-controls",
                "scene-shots",
                "scene-direct",
                "held-scores",
                "held-routes",
                "held-commit",
                "sustain-runs",
            )
        },
    )
    stock = get("supply-counts")
    grants = get("prepared-rebuild")
    peaks = get("peak-commands")
    check([len(stock[k]) for k in ("rows", "priority", "ties")] == [252, 27, 18], "item controls")
    check(
        [len(grants[k]) for k in ("basic", "duplicates", "caps", "controls")]
        == [384, 130, 130, 27],
        "rebuild controls",
    )
    check(
        len(peaks["rows"]) == len(peaks["intermediate"]) == 48 and len(peaks["curves"]) == 16,
        "item command controls",
    )
    out["preparation"] = dict(
        **take(grants, "scope columns donors prepared controls"),
        sample=[grants[k][0] for k in ("basic", "duplicates", "caps")],
        inventory=take(stock, "scope columns kind_layout priority ties"),
        row_sha256={k: stamp(k) for k in ("supply-counts", "prepared-rebuild")},
    )
    out["peak_commands"] = peaks
    spells = get("spell-sets")
    trigger = get("spell-trigger")
    book = get("spell-catalog")
    gate = get("spell-gate")
    repay = get("spell-return")
    check(
        [sum(r[6] == kind for r in book["rows"]) for kind in ("onmyo", "summon")] == [123, 96],
        "notification family",
    )
    check(
        len(spells["rows"]) == 1024 and sum(bool(r[5]) for r in spells["rows"]) == 302,
        "wearable spell sources",
    )
    check(
        len(gate["gates"]) == 30
        and len(trigger["rows"]) == 36
        and trigger["reverse_repeats"] == 12,
        "source availability",
    )
    check(
        [t[-1][2] for t in trigger["rows"][:12]]
        == [1033, 1408, 930, 1011, 622, 622, 940, 1280, 845, 884, 808, 808],
        "cast controls",
    )
    check(
        [t[8] for t in repay["rows"][:6]] == [7, 8, 7, 7, 9, 8]
        and sum(len(t[9]) for t in repay["rows"]) == 96,
        "refund",
    )
    out["spell_response"] = dict(
        equipment=take(spells, "scope items item_columns columns"),
        trigger=trigger,
        actors=gate,
        replenish=repay,
        row_sha256={k: stamp(k) for k in ("spell-catalog", "spell-equipment", "spell-sets")},
    )
    ignition = get("ignition-set")
    pulses = get("ignition")
    chain = get("ignition-chain")
    check(
        len(ignition["rows"]) == 512
        and sum(t[2] for t in ignition["rows"]) == 18
        and len(pulses["rows"]) == 16,
        "ignition controls",
    )
    check(
        [
            chain["rows"][k]["default"]["total"]
            for k in ("ninja_water_sword_water", "talons_ranretsu_ren")
        ]
        == [8785, 11271],
        "two resource schedules",
    )
    out["ignition"] = dict(
        sources=take(ignition, "scope sources columns"),
        pulses=pulses,
        scope=chain["scope"],
        chains={
            k: {
                name: take(
                    case, "initial recover disabled coating hits total frames payments terminal"
                )
                for name, case in row.items()
            }
            for k, row in chain["rows"].items()
        },
        step_examples=[v["default"]["steps"][:2] for v in chain["rows"].values()],
        row_sha256={k: stamp(k) for k in ("ignition-set", "ignition-chain", "ignition-equipment")},
    )
    modifiers = get("combat-sets")
    ailments = get("ailment-records")
    receiver = get("target-status")
    bonuses = get("target-bonus")
    check(
        len(modifiers["rows"]) == 767
        and len(ailments["tests"]) == 256
        and sum(r[3] for r in ailments["entries"]) == 4,
        "current conditions",
    )
    check(
        len(receiver["rows"]) == 3 and all(len(r) == 12 for r in receiver["rows"].values()),
        "receiver objects",
    )
    check(
        [r[8][2] for r in bonuses["rows"]["3"]["rows"][24:32]]
        == [721, 856, 721, 856, 856, 910, 964, 1004],
        "count bonus",
    )
    check([bonuses["rows"]["2"]["rows"][j][8][2] for j in (9, 41)] == [978, 746], "water bonus")
    out["receiver_status"] = dict(
        sources=take(modifiers, "scope sources options curves columns"),
        state=receiver,
        counter=ailments,
        bonuses=bonuses,
        row_sha256={k: stamp(k) for k in ("combat-equipment", "combat-sets")},
    )
    graces = get("combat-stacks")
    events = get("stack-windows")
    peers = get("peer-states")
    check(
        [r[1][-1][0] for r in graces["sequences"]] == [877, 846] and len(graces["gates"]) == 24,
        "grace totals",
    )
    check(
        [len(events[x]) for x in ("interval", "response", "loss")] == [35, 49, 20], "grace controls"
    )
    check(
        len(peers["rows"]) == 36 and [r[-1][1][2] for r in peers["coated"]] == [1122, 1082],
        "water coating",
    )
    check(
        [r[4][2] for r in peers["rows"][:9]] == [933, 622, 933, 933, 933, 622, 622, 933, 622],
        "association",
    )
    out["stack_sequences"] = dict(
        timelines=graces,
        windows=events,
        association=peers,
        row_sha256={k: stamp(k) for k in ("combat-stacks", "stack-windows", "peer-states")},
    )
    ch = get("channel-contact")
    cases = get("channel-cases")
    after = get("reapply")
    check(
        [r["first_proc"] for r in cases["cases"]] == [13, 14, 45, 59, None, None, 45, 45],
        "profile crossings",
    )
    check(
        sum(len(r["steps"]) for r in cases["cases"]) == 223 and len(cases["timing"]) == 7,
        "profile cases",
    )
    check([r["history"][-1][0] for r in after["rows"]] == [911, 986, 701], "cleared")
    check(
        [x[0][2] for x in ch["rows"]["registered"]] == [842] * 9 + [1251] * 2,
        "no retroactive damage",
    )
    out["water_application"] = dict(
        control=ch,
        scope=cases["scope"],
        timing=cases["timing"],
        columns=cases["rate_columns"],
        placements=[
            dict(
                site=r["target"]["loc"],
                rates=r["rates"],
                first=r["steps"][0],
                crossing=r["first_proc"],
                next_hit=r["next_hit"],
            )
            for r in cases["cases"]
        ],
        expiry=[
            dict(
                site=r["site"],
                refresh=r["refresh"],
                first=len(r["first"]),
                second=len(r["second"]),
                last=r["history"][-1],
                boundary=r["boundary"],
            )
            for r in after["rows"]
        ],
        row_sha256={k: stamp(k) for k in ("channel-contact", "channel-cases", "reapply")},
    )
    capacity = get("sf-capacity")
    scalars = get("sf-source")
    empire = get("empire")
    charged = get("empire-charge")
    check(
        capacity["base"] == 500 and len(capacity["rows"]) == 128 and len(scalars["rows"]) == 24,
        "resource inputs",
    )
    check(
        len(empire["rows"]) == 256 and sum(a[5] == [6, 1] for a in empire["rows"]) == 10,
        "two set coexistence",
    )
    check(
        [sum(z[3][2] for z in r["steps"]) for r in charged["rows"]]
        == [11067, 9156, 10550, 9121, 9808, 8480, 8208, 8208] * 2,
        "two hands",
    )
    out["sf_inputs"] = dict(
        ceiling=capacity,
        scalars=scalars,
        pieces=empire["pieces"],
        both=[r for r in empire["rows"] if r[5] == [6, 1]],
        curve=charged["curve"],
        scope=charged["scope"],
        totals=[
            [r["hand"], r["disabled"], r["cap"], sum(z[3][2] for z in r["steps"])]
            for r in charged["rows"]
        ],
        row_sha256={
            k: stamp(k)
            for k in ("sf-source", "sf-capacity", "empire", "empire-charge", "empire-equipment")
        },
    )
    credit = get("channel-credit")
    rolls = get("credit-gear")
    grade = get("credit-stacking")
    routes = get("credit-routes")
    abi = get("credit-controls")
    check(
        len(rolls["rows"]) == 512 and len(grade["rows"]) == 192 and len(rolls["witnesses"]) == 27,
        "credit gear",
    )
    check(
        sum(r["hits"] for tests in credit["rows"].values() for r in tests.values()) == 658,
        "credit trajectories",
    )
    check(
        sum(len(r["rows"]) for cases2 in routes["rows"].values() for r in cases2) == 48,
        "paid routes",
    )
    check([v["controls"][0][3] for v in abi["rows"].values()] == [9455, 15005], "matched scores")
    out["sf_credit"] = dict(
        grids=credit["keys"],
        option=credit["option"],
        scope=credit["scope"],
        probes={
            k: {
                label: take(x, "hits procs total relation initial_grades")
                for label, x in tests.items()
            }
            for k, tests in credit["rows"].items()
        },
        witnesses=take(rolls, "witness_columns witnesses groups fields positions"),
        passive=grade["skill"],
        ablations=abi,
        choices=routes["candidates"],
        integration={
            name: [
                dict(
                    **take(item, "loc progression learned order"),
                    rows={
                        k: take(v, "inventory attack grades ki hits procs capacity score trace")
                        for k, v in item["rows"].items()
                    },
                )
                for item in seq
            ]
            for name, seq in routes["rows"].items()
        },
        row_sha256={
            k: stamp(k)
            for k in (
                "credit-equipment",
                "credit-gear",
                "credit-stacking",
                "channel-credit",
                "credit-routes",
                "credit-controls",
            )
        },
    )
    order = get("confusion")
    grouped = get("channel-batch")
    life = get("confusion-timers")
    rotated = get("channel-mix")
    check(
        (len(order["rows"]), len(order["controls"]), len(grouped["rows"])) == (48, 7, 30),
        "mixed admission",
    )
    lifetimes = [x[2][-1][0] for x in life["rows"]]
    check(lifetimes == [911, 502, 502, 502, 702, 502, 702], "coordinated expiry")
    sums = [
        [
            gap,
            sequence,
            sum(len(s[2]) for s in segments),
            int(sum(x[0][2] for s in segments for x in s[2])),
            sum(len(s[5]) for s in segments),
        ]
        for gap, sequence, segments in rotated["rows"]
    ]
    check(
        [x[3] for x in sums] == [74642, 69212, 61244, 51742] * 2 and sum(x[2] for x in sums) == 464,
        "coating rotations",
    )
    out["confusion"] = dict(
        lifetimes=lifetimes,
        orders=len(order["rows"]),
        grouped=len(grouped["rows"]),
        controls=[(o, r[-1][2][-1]) for o, r in order["controls"]],
        examples=[z for z in order["rows"] if z[1] == [1, 2, 22, 0]],
        rotations=sums,
        order_fields=take(order, "columns state channels"),
        timers=[[a, b, t[-2:], len(y)] for a, b, t, y in life["rows"]],
        row_sha256={
            k: stamp(k) for k in ("confusion", "channel-batch", "confusion-timers", "channel-mix")
        },
    )
    allroutes = get("grace-routes")
    weighted = get("grace-compare")
    check(
        sum(len(g["steps"]) for case in allroutes["rows"] for g in case["runs"]) == 612,
        "complete strikes",
    )
    check(
        [sum(n for _, n in v["choices"]) for v in weighted["sets"]] == [5151] * 4,
        "complete weight sweeps",
    )
    out["grace_ranking"] = dict(
        coverage=allroutes["scope"],
        comparison=weighted,
        packets=[
            [g["score"], [s[6][2] for s in g["steps"]]]
            for c in allroutes["rows"][:3]
            for g in c["runs"]
        ],
        row_sha256={k: stamp(k) for k in ("grace-routes", "grace-compare")},
    )
    direct = get("snapshot-region")
    tracks = get("snapshot-area")
    world = get("snapshot-world")
    region = get("region-source")
    area = get("area-source")
    impact = get("world-replay")
    check(
        [len(z["rows"]) for z in (direct, tracks, world, impact)] == [10, 10, 256, 32],
        "progress field replay",
    )
    check(
        len(direct["rewards"]) == 60
        and len(region["cases"]) == 120
        and len(region["trials"]) == 240,
        "region branch tests",
    )
    check(
        [len(area[k]) for k in ("boundaries", "rows", "omitted", "lane_cases")]
        == [504, 50, 42, 60],
        "area checks",
    )
    check(
        sum(x["hits"] for x in impact["rows"]) == 1504 and impact["rows"][-1]["total"] == 43899,
        "retained controls",
    )
    out["world_sources"] = dict(
        player=take(direct, "scope maps rows"),
        world_fields=world["fields"],
        area_fields=tracks,
        raw_to_effective=[r for r in region["selectors"] if r[2]],
        gates=take(region, "scope gifts regional"),
        progression=take(area, "scope counts categories columns rows"),
        projections=take(impact, "scope groups panel"),
        paid=[{k: v for k, v in x.items() if k != "damage"} for x in impact["rows"]],
        row_sha256={
            k: stamp(k)
            for k in (
                "snapshot-region",
                "snapshot-area",
                "snapshot-world",
                "region-source",
                "area-source",
                "world-replay",
            )
        },
    )
    earned = get("boon-source")
    titles = get("title-source")
    pricing = get("title-budget")
    special = get("session-source")
    progress = get("progress-replay")
    check(
        [len(earned[k]) for k in ("purchases", "thresholds", "paired")] == [95, 300, 24],
        "jade coverage",
    )
    check(
        [len(titles[k]) for k in ("trials", "singles", "controls")] == [32, 36, 8], "title coverage"
    )
    check(
        sum(len(z[-1]) for z in pricing["rows"]) == 344
        and all(r[1:] == [2000, 2000, 0] for r in pricing["cases"][1]["balances"]),
        "category price sums",
    )
    check(
        titles["controls"][1][2]
        == pricing["cases"][1]["titles"][2]
        == progress["groups"]["titles"],
        "matched full-rank projections",
    )
    check(
        earned["paired"][0][4] == progress["groups"]["earned"] == progress["groups"]["spent"],
        "spent versus earned",
    )
    check(
        [len(special[k]) for k in ("singles", "matrix", "lengths")] == [84, 192, 7], "mode inputs"
    )
    check(
        sum(x["hits"] for x in progress["rows"]) == 780 and progress["rows"][-1]["total"] == 46910,
        "account projections",
    )
    out["account_sources"] = dict(
        boons=take(earned, "scope contract tags cuts ranks schema paired"),
        titles=take(titles, "scope tag fields catalog schema"),
        prices=pricing,
        mode=take(special, "scope catalog fields schema"),
        projection=take(progress, "scope panel groups"),
        paid=[{k: v for k, v in x.items() if k != "damage"} for x in progress["rows"]],
        row_sha256={
            k: stamp(k)
            for k in (
                "title-budget",
                "title-source",
                "boon-source",
                "session-source",
                "progress-replay",
            )
        },
    )
    return out


if __name__ == "__main__":
    data = spine()
    write("combat-evidence.json", data)
    print("evidence", list(data), len(data["native_receipts"]))
