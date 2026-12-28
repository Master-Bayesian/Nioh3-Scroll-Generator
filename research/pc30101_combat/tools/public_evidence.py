"""Project reviewed results into a shareable index. Never export source resource tables."""

import hashlib
import json
import os
import re
from pathlib import Path

EXPECTED = """
format version date_utc boundary build pointer_bases virtual_slot_examples rea anchors
native_receipts receipt_note curves clans collection dispatcher sets arts first_packet cores
actions statuses kodama_merit geometry damage_scale defaults full_hit equipment_values scaling
spirits stat_assembly writer by_row group_expansion weight_and_agility scroll_path_hits
versatility joint_sets passive_skills mystic skill_volumes ng4_loadout arts_proficiency
atago_contacts encounter_levels enemy_stats stone_and_vitals periodic debits projectiles
historical_scenarios ki_actions water_loadouts owned_replay separate_spirit_attack
target_calibration variant_spells receiver_settlement point_budget extra_allocation
profile_fields profile_supplement inventory_ranking three_objectives skill_balance
temporary_element gear_filters critical_life event_rebuild change_consumption neutral_controls
preparation peak_commands spell_response ignition receiver_status stack_sequences
water_application sf_inputs sf_credit confusion grace_ranking world_sources account_sources
""".split()

# Retain the measurements, schemas and source joins, but omit the underlying data series.
PRIVATE = """
scaling.curve_including_zero world_sources.gates.gifts world_sources.gates.regional
world_sources.progression.counts world_sources.progression.categories
account_sources.boons.cuts account_sources.boons.ranks account_sources.titles.catalog
account_sources.prices.rows account_sources.mode.catalog event_rebuild.lookup.items
event_rebuild.lookup.events event_rebuild.lookup.tiers event_rebuild.lookup.guardian_lines
event_rebuild.lookup.skill_fields receiver_status.sources.curves
""".split()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def compact(value):
    return json.dumps(value, ensure_ascii=False, allow_nan=False, separators=(",", ":"))


def render(value, depth=0):
    """Keep individual experiments together without producing unreviewable lines."""
    raw = compact(value)
    if len(raw) < 480 or not isinstance(value, (dict, list)):
        return raw
    pad = "  " * depth
    child = pad + "  "
    if isinstance(value, dict):
        start, stop = "{", "}"
        parts = (compact(k) + ": " + render(v, depth + 1) for k, v in value.items())
    else:
        start, stop = "[", "]"
        parts = (render(v, depth + 1) for v in value)
    return start + "\n" + ",\n".join(child + x for x in parts) + "\n" + pad + stop


def project(base):
    directory = base / "records"
    original = (directory / "combat-evidence.json").read_bytes()
    data = json.loads(original)
    raw = (directory / "optimizer-regression.json").read_bytes()
    contract = json.loads(raw)
    if (
        list(data) != EXPECTED
        or data["version"] != "PC 3.01.01"
        or contract["version"] != data["version"]
        or data["build"]["executable_sha256"] != contract["exe_sha256"]
        or len(data["native_receipts"]) != 174
        or len(data["anchors"]) != 542
    ):
        raise ValueError("Review the changed source schema and version before sharing")
    if len(contract["rows_sha256"]) != 12:
        raise ValueError("Incomplete reference")
    for name, stamp in contract["rows_sha256"].items():
        if not re.fullmatch("[a-z0-9-]+", name):
            raise ValueError("Unexpected fixture name")
        if digest((directory / (name + ".json")).read_bytes()) != stamp:
            raise ValueError("Changed reference " + name)
    missing = {}
    for path in PRIVATE:
        parent = data
        fields = path.split(".")
        for field in fields[:-1]:
            parent = parent[field]
        value = parent.pop(fields[-1])
        missing[path] = dict(count=len(value), compact_sha256=digest(compact(value).encode()))
    data["public_reference"] = dict(
        scope="Derived results and controlled examples. Source tables are represented by counts and digests. Local record hashes refer to the original replay.",
        summary_sha256=digest(original),
        contract_sha256=digest(raw),
        omitted_fields=missing,
    )
    result = render(data) + "\n"
    if json.loads(result) != data:
        raise ValueError("Projection changed an observed value")
    if re.search(r"(?i)(?:[a-z]:[\\/]|/users/|/home/|[0-9a-f]{80,})", result):
        raise ValueError("Review local identifiers or long byte fields")
    out = base / "public" / "combat-evidence.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(result, encoding="utf-8", newline="\n")
    print("PASS", len(data["native_receipts"]), "receipts", digest(out.read_bytes()))


if __name__ == "__main__":
    project(Path(os.environ["DLC2_RESEARCH"]))
