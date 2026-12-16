"""Channel-bound release verification with an offline GitHub fixture."""
from __future__ import annotations

import importlib.util
from pathlib import Path
from unittest.mock import patch

import pytest


def load_verifier():
    path = Path(__file__).resolve().parents[1] / "verify_release_artifacts.py"
    spec = importlib.util.spec_from_file_location("verify_release_artifacts", path)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


verifier = load_verifier()


@pytest.mark.parametrize("version", ["v0.1.2", "1.2", "1.2.0-beta", "1.2.0-beta.x", "1.2.0-a.1", "1.2.0+build"])
def test_reject_unroutable_versions(version):
    with pytest.raises(ValueError):
        verifier.release_channel(version)


@pytest.mark.parametrize("version,channel", [
    ("1.2.3", "stable"), ("1.2.4-beta.1", "beta"), ("1.2.4-rc.2", "beta")
])
@pytest.mark.parametrize("fault", ["none", "wrong-channel", "wrong-tag", "wrong-flag", "draft", "missing-asset", "corrupt"])
def test_public_channel_binding(tmp_path, version, channel, fault):
    repo = "owner/repo"
    beta = channel == "beta"
    names = verifier.asset_names(version)
    for name in names:
        (tmp_path / name).write_text(name, encoding="utf-8")
    release = {
        "id": 42,
        "tag_name": f"v{version}" if fault != "wrong-tag" else "v0.0.0",
        "draft": fault == "draft",
        "prerelease": beta if fault != "wrong-flag" else not beta,
        "assets": [{"name": name, "digest": f"sha256:{verifier.sha256_file(tmp_path / name)}"} for name in names],
    }
    if fault == "missing-asset":
        release["assets"].pop()
    if fault == "corrupt":
        release["assets"][0]["digest"] = "sha256:0"
    base = f"https://api.github.com/repos/{repo}/releases"
    urls = {f"{base}/latest": release}
    feed = f"https://github.com/{repo}/releases/latest/download/tauri-update.json"
    if beta:
        urls[f"{base}/latest"] = {"id": 30, "tag_name": "v1.2.3", "draft": False, "prerelease": False}
        urls[f"{base}/tags/v{version}"] = release
        feed = verifier.tag_url(repo, version, "tauri-update.json")
        for asset in release["assets"]:
            asset["browser_download_url"] = verifier.tag_url(repo, version, asset["name"])
        urls[f"{base}?per_page=20"] = [release]
    urls[feed] = {"version": version, "channel": channel if fault != "wrong-channel" else "other"}
    result = verifier.Report()
    with patch.object(verifier, "fetch_json", side_effect=urls.__getitem__) as get:
        identity = verifier.verify_public(tmp_path, version, "a" * 40, repo, None, result)
    assert result.passed == (fault == "none")
    assert get.call_count == len(urls)
    assert identity["release_id"] == 42
    assert identity["channel"] == channel
    if beta:
        assert identity["stable_id"] == 30
