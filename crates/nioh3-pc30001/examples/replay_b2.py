"""Reproduce the ordered native-result digest without rewriting private evidence.

Run with tools/run_python_tests.ps1 -ScriptPath <this file> -ScriptArgument <REA root>.
"""
import hashlib
import json
import runpy
import sys
from pathlib import Path

sys.dont_write_bytecode = True
root = Path(sys.argv[1]).resolve()
script = root / "02_equipment_core/verify_b2_unicorn.py"
proof = json.loads(script.with_name("B2_UNICORN_PROOF.json").read_bytes())
assert hashlib.sha256(script.read_bytes()).hexdigest() == proof["script_sha256"]
sys.path.insert(0, str(root.parent / "dlc2-pc30001-port-20261216/research"))
import pc3_model

observations = []


def observe(frame, event, _arg):
    if event == "return" and frame.f_code.co_name == "eq" and frame.f_code.co_filename == str(script):
        observations.append([frame.f_locals["label"], frame.f_locals["actual"]])


def compare(_path, report):
    assert report == proof


pc3_model.write = compare
sys.setprofile(observe)
try:
    runpy.run_path(str(script), run_name="__main__")
finally:
    sys.setprofile(None)
assert len(observations) == sum(proof["checks"].values())
encoded = json.dumps(observations, default=bytes.hex, separators=(",", ":")).encode()
print("B2 native projections SHA-256", hashlib.sha256(encoded).hexdigest())
