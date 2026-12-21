"""Regression tests for the solidified PC 2.02 / 3.0.2.0 Grace & scroll state machine."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys


def _load_state_machine():
    module_path = Path(__file__).resolve().parents[2] / "research" / "pc3_double_grace_state_machine.py"
    spec = importlib.util.spec_from_file_location("pc3_double_grace_state_machine", module_path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


SM = _load_state_machine()


def test_normalize_scroll_record_matches_0x250000c() -> None:
    # Valid scroll mode 0x12 (18) retains its template key while clamping R5 -> R4.
    assert SM.normalize_scroll_record(0x1E82, 18, 5, 1, False, 0, 1, 10, 0, 11, 1) == (
        0x1E82,
        4,
        1,
        1,
        1,
        10,
    )
    # Non-0x12 row with present lookup rewrites the key to 0x516D516D.
    assert SM.normalize_scroll_record(1, 3, 5, 5, False, 1, 1, 10, 0, 11, 2) == (
        0x516D516D,
        4,
        4,
        1,
        1,
        10,
    )
    # Class 5 clamps both +0x10 and +0x12 to 0x0B22.
    assert SM.normalize_scroll_record(0xD523, 18, 5, 5, False, 250, 1, 10, 0, 100, 5) == (
        0xD523,
        4,
        4,
        200,
        0x0B22,
        0x0B22,
    )
    # DLC2 entitlement gate true skips normalization completely even for out-of-range values.
    assert SM.normalize_scroll_record(1, 3, 5, 5, True, 0, 1, 10, 0, 11, 5) == (
        1,
        5,
        5,
        0,
        0,
        11,
    )


def test_all_eleven_bfs_profiles_match_verified_fixpoints() -> None:
    results = {entry["label"]: entry for entry in SM.run_all_profiles()}
    assert set(results) == set(SM.EXPECTED_PROFILES)

    for label, expected in SM.EXPECTED_PROFILES.items():
        actual = results[label]
        assert actual["fixpoint"] is True
        assert actual["states"] == expected["states"], label
        assert actual["transitions"] == expected["transitions"], label
        assert actual["max_depth"] == expected["max_depth"], label
        assert set(actual["hits"]) == expected["hits"], label

    # Fault-injection controls must both violate DOUBLE in exactly two steps.
    eq_fault = results["A 302 fault"]["witness"]["302 DOUBLE"]
    assert [step[0] for step in eq_fault] == ["FreshDrop accessory_plain R4", "PenanceDeposit"]

    sc_fault = results["B 302 fault"]["witness"]["302 DOUBLE"]
    assert [step[0] for step in sc_fault] == ["ScrollDrop E604 rev1 R4", "Merge R5"]


def test_scroll_baseline_witnesses_capture_real_native_anomalies() -> None:
    b302 = SM.run_bfs("B", 302)
    assert not any(
        violation in b302["hits"] for violation in ("302 DOUBLE", "302 UNMARKED", "302 BOTH")
    )

    stuck_ops = [step[0] for step in b302["witness"]["302 STUCK"]]
    assert stuck_ops == ["ScrollDrop 1E82 rev1 R4", "Merge R5"]

    down_ops = [step[0] for step in b302["witness"]["302 DOWN"]]
    assert down_ops == ["ScrollDrop 1E82 rev1 R4", "Merge R5", "LoadNormalize False"]

    # Confirm the independent rev1 Eye downgrade (`R5 -> R4`) is also witnessed.
    down_eye_ops = [step[0] for step in b302["witness"]["302 DOWN Eye"]]
    assert down_eye_ops[-1] == "Eye success"
    assert b302["witness"]["302 DOWN Eye"][-1][1][2] == 4

    over_ops = [step[0] for step in b302["witness"]["302 OVER"]]
    assert over_ops == ["ScrollDrop 1E82 rev1 R4", "Merge R5", "Add_Revision", "LoadNormalize False"]
