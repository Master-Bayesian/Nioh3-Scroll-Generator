"""Read-only Unzen chest diagnostics. No game mutation is available."""
import argparse
import struct
import sys

from live_bridge import _LiveSession

TARGET = 0x8A2F16
SITES = {
    "BuildItem": 0x34694C, "AddItem": 0x582204, "OrMaskA": 0xAE3D78,
    "FindNode": 0x262434, "DrainPickupQueue": 0x1390B80, "Call": 0x25FFF8,
}


def snapshot(session):
    read = session.rpm

    def ptr(address):
        return struct.unpack("<Q", read(address, 8))[0]

    manager = ptr(session.base + 0x4EB5068)
    head, count = struct.unpack("<QQ", read(manager + 0x250, 16))
    if not 1 <= count <= 100000:
        raise RuntimeError("Unexpected object count")
    links = read(head, 16)
    node, last = struct.unpack("<QQ", links)
    prev = head
    matches = []
    for _ in range(count):
        if node == head:
            raise RuntimeError("Early list termination")
        row = read(node, 0x30)
        nxt, back, key = struct.unpack_from("<QQI", row)
        if back != prev:
            raise RuntimeError("Broken object links")
        if key == TARGET:
            matches.append((node, row[16:]))
        prev, node = node, nxt
    if node != head or prev != last or links != read(head, 16) or len(matches) != 1:
        raise RuntimeError("Unstable list or ambiguous target")
    capacity = struct.unpack("<6I", read(ptr(session.base + 0x4EB50C0) + 0x5FF0, 24))
    return matches[0], capacity


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true")
    mode.add_argument("--execute", action="store_true")
    parser.add_argument("--confirm-backup", action="store_true")
    args = parser.parse_args()
    if args.execute or args.confirm_backup:
        parser.error("Execution disabled: missing verified Phase 14 blueprint")
    with _LiveSession(writable=False) as session:
        print(f"READ ONLY | PID {session.pid} | {session.version} | unverified diagnostics")
        for name, rva in SITES.items():
            raw = session.rpm(session.base + rva, 16)
            print(f"{name} +{rva:#x} UNVERIFIED {raw.hex(' ')}")
            if name == "Call" and (raw[0] != 0xE8 or
                    rva + 5 + struct.unpack_from("<i", raw, 1)[0] != SITES["DrainPickupQueue"]):
                raise RuntimeError("Unexpected direct call target")
        result = snapshot(session)
        if result != snapshot(session):
            raise RuntimeError("Snapshots disagree")
        (address, data), capacity = result
        mask = struct.unpack_from("<I", data, 4)[0]
        print(f"{TARGET:#x} N={address:#x} state={data[8:16].hex(' ')} global={mask:#010x}")
        for offset in range(0x20, 0x30, 4):
            value = struct.unpack_from("<I", data, offset - 16)[0]
            print(f"N+{offset:#x}={value:#010x} bit100={value & 0x100:#x}")
        print("Capacity:", capacity)
        raise RuntimeError("Missing trusted fingerprints, cycle index and inventory layout. Baseline unknown.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError) as error:
        print(f"FAIL CLOSED: {error}", file=sys.stderr)
        sys.exit(1)
