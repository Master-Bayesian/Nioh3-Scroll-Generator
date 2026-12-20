"""Compile the five native SDR replacements and adapt pinned injection reads."""

from pathlib import Path
import subprocess
import sys


SHADERS = {
    "DA09ACE3": "bloom",
    "6DDCBB4C": "grain",
    "84BB1EEF": "sharpness",
    "7D8A20C5": "output",
    "D2B8CD28": "output",
}


def main() -> None:
    game, output, fxc, embed = map(Path, sys.argv[1:])
    shader_header = game.parent.parent / "mods" / "shader.hpp"
    original = shader_header.read_text(encoding="utf-8")
    # Pinned upstream exposes its mutable payload address directly in four places.
    # In this single-addon build, each GPU upload takes an immutable thread-local copy.
    for old, new in [
        ("{shader_injection, shader_injection_size}", "{RENODX_NIOH3_INJECTION_SNAPSHOT(), shader_injection_size}"),
        ("std::memcpy(mapped_data, shader_injection,", "std::memcpy(mapped_data, RENODX_NIOH3_INJECTION_SNAPSHOT(),"),
    ]:
        if original.count(old) != 2:
            raise RuntimeError(f"Unexpected pinned RenoDX injection sites: {old}")
        original = original.replace(old, new)
    shader_header.write_text(original, encoding="utf-8")

    headers = []
    for shader_id, prefix in SHADERS.items():
        name = f"0x{shader_id}"
        binary = output / f"{name}.cso"
        assembly = output / f"{name}.asm"
        source = game / f"{prefix}_{name}.ps_5_1.hlsl"
        subprocess.run([
            fxc, "/T", "ps_5_1", "/D", "__SHADER_TARGET_MAJOR=5", "/D",
            "__SHADER_TARGET_MINOR=1", "/D", "NDEBUG=1", "/O3", "/nologo",
            "/Qstrip_reflect", "/E", "main", "/Fo", binary, "/Fc", assembly, source,
        ], check=True)
        if not any("[13:13]" in line and "space=50" in line for line in assembly.read_text().splitlines()):
            raise RuntimeError(f"Incorrect injected constant buffer binding in {source.name}")
        subprocess.run([embed, binary, output / f"{name}.h"], check=True)
        headers.append(f'#include "{name}.h"')
    (output / "shaders.h").write_text("\n".join(headers) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
