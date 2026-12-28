"""Import historical balances as float32. Keep direct writes and sampled observations distinct."""

import json

from lab import OLD, check, digest
from machine import f, fl

ROOT = OLD / "live-sustained-20261123"
FILES = (
    OLD / "ki-write-live-20261113/FULL_CAST_EVIDENCE.json",
    ROOT / "modeling-pass1/MODELING_REPORT.json",
    ROOT / "modeling-pass2/MODELING_REPORT_PASS2.json",
    ROOT / "modeling-pass3/MODELING_REPORT_PASS3.json",
)


def source():
    hashes = [digest(path.read_bytes()) for path in FILES]
    check(
        hashes
        == [
            "d07af4385a06ce1405436e072fac1521ef958dca81a5bcfe816a1fe30174df6c",
            "2cfdf56e0e69f16bb8e21c953deb070946a176e95f152b14d57e4960e53b4fc0",
            "3349eb9594abb7dcdc601f176644efed8edf210fab75036c9563f018bc455240",
            "bdde18f945d693079351844b7e073133d722c5c8c7db414e742a015ccaf62f35",
        ],
        "observed records",
    )
    k, a, b, c = [json.loads(p.read_text(encoding="utf-8-sig")) for p in FILES]
    rows = {"reaper": [q["after"] for q in k["cast"]]}
    print("files", hashes, flush=True)
    for key, record in a["skills"].items():
        rows[key] = [q["observed"]["after"] for q in record["comparisons"]]
    for key, record in b["skills"].items():
        rows[key] = [q["ki_after"] for q in record["debit_intervals"]]
    for key in ("uzushio", "soryu"):
        rows[key] = [q["ki_after"] for q in c[key]["poll"]["debit_trace"]]
    out = {}
    for name, values in rows.items():
        v = [fl(x) for x in values]
        sha = digest(b"".join(f(x) for x in v))
        print(name, len(v), sha, v[:2], v[-2:], flush=True)
        out[name] = v
    check(
        [digest(b"".join(f(x) for x in v)) for v in out.values()]
        == [
            "98166a9a7bd63cb6fb3094dfffc1f2cc3364285b426158a321eb84b96faca67f",
            "56f9cb655a3cf928cda164d5de79af08b56773cb7a5e6ad5ebf953170c99dac6",
            "56f9cb655a3cf928cda164d5de79af08b56773cb7a5e6ad5ebf953170c99dac6",
            "aaac799d603876241bc07f20bdb991fc01f9628241ed9c6821012ec7c3724ef4",
            "9f3d73a9eeaed14ea130877ec8c8ddad3b21e4d9b5a25188b0a93761c58a4dcd",
            "474c2146b37cd7b72492c92d254af7fdc11a8efecac044be2f8dd7b14a690f9f",
            "474c2146b37cd7b72492c92d254af7fdc11a8efecac044be2f8dd7b14a690f9f",
            "7f373954eaf220a8c90089f2fbf989f6a3c0935191cc5c3e36d2e0ca8d457c56",
            "46fa4a719dcdf60a406503a164c2b951246c8522857faeb599ff4275f8e0a25b",
            "84395a9a6708e25dafa8fe8062fd431ccc8739fbc311349dbd6cbe2cc91d6c7b",
            "8d71d832e25d09d48aaab9327227f325c76488612db9d85c06b1a292605e09c4",
        ],
        "observed balances",
    )
    return hashes, out


if __name__ == "__main__":
    source()
