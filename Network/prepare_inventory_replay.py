"""Extract inventory application messages for offline codec comparisons."""
import argparse
from collections import Counter
import hashlib
import json
import mmap
from pathlib import Path
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "AC2E/emulator/tools"))
from capture_packets import reassemble


def recorded_pack_layout(arguments):
    """Read the reviewed 2017 player-load graph directly, independently of the bridge."""
    if len(arguments) % 4:
        return None
    # Five references including an RList of four segment descriptors. Match
    # the heap class, field count and int tags as well as the reference order.
    # A different class/layout needs its own capture before using this oracle.
    header = struct.pack("<4I", 0x44000100, 0, 0xFFFF0065, 4)
    start = arguments.find(header)
    while start >= 0:
        if start >= 24 and start % 4 == 0 and start + 148 <= len(arguments):
            size, root, *ids = struct.unpack_from("<6I", arguments, start - 24)
            refs = struct.unpack_from("<4I", arguments, start + 16)
            if size == 5 and len(set([root, *ids])) == 5 and tuple(ids) == refs:
                descriptors = []
                for index in range(4):
                    fields = struct.unpack_from("<7I", arguments, start + 36 + 28 * index)
                    capacity, used = fields[4:6]
                    if (fields[:4] != (0x44000100, 0, 0x1AF60000, 2) or fields[6] != 0x202
                            or not 0 < capacity <= 1024 or used > capacity):
                        break
                    descriptors.append((capacity, used))
                if len(descriptors) == 4:
                    return tuple(descriptors)
        start = arguments.find(header, start + 4)
    return None


def audit(paths, pack_cases=None):
    seen = set()
    readable = 0
    selectors, directions, queues, issues = Counter(), Counter(), Counter(), Counter()
    script_counts = Counter()
    cases = []
    for path in paths:
        with path.open("rb") as stream:
            if not stream.seek(0, 2):
                issues["empty capture"] += 1
                continue
            with mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as raw:
                digest = hashlib.sha256(raw).hexdigest()
                if digest in seen:
                    continue
                seen.add(digest)
                any_message = False
                try:
                    for ordinal, message in enumerate(reassemble(raw, issues)):
                        any_message = True
                        b = message.data
                        if len(b) < 12:
                            continue
                        envelope, function, size = struct.unpack_from("<III", b)
                        if envelope == 0x1002A:
                            queues[message.queue] += 1
                        if envelope not in (0x10053, 0x10066) or size != len(b) - 12:
                            continue
                        side = "request" if envelope == 0x10053 else "reply"
                        script_counts[f"{side} {function:08x}"] += 1
                        if pack_cases is not None and side == "reply" and function == 0x82120027:
                            layout = recorded_pack_layout(b[12:])
                            if layout and layout not in pack_cases:
                                pack_cases[layout] = {"capture": digest, "ordinal": ordinal,
                                                      "arguments": list(b[12:]), "segments": layout}
                        if function >> 16 != 0x820E:
                            continue
                        selectors[f"{side} {function:08x}"] += 1
                        if function == 0x820E0036 and side == "request" and len(b) == 296:
                            direction, = struct.unpack_from("<I", b, 88)
                            directions[direction] += 1
                            if direction not in (20, 33, 34, 36):
                                continue
                        elif side == "request" and (function, len(b)) in ((0x820E000C, 24), (0x820E0049, 296)):
                            pass
                        elif side == "request" and function in (0x820E0065, 0x820E0068, 0x820E006C) and len(b) in (112, 116):
                            pass
                        elif side == "reply" and function in (0x820E006A, 0x820E006C, 0x820E006D) and len(b) <= 2048:
                            pass
                        else:
                            continue
                        cases.append({"capture": digest, "ordinal": ordinal, "wire": list(b)})
                except ValueError as error:
                    issues[str(error)] += 1
                readable += any_message
    return {"unique": len(seen), "readable": readable, "selectors": selectors,
            "script_counts": script_counts, "move_types": directions, "creation_queues": queues, "issues": issues, "cases": cases}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", nargs="+", type=Path, help="capture, or directory of captures")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--pack-output", type=Path,
                        help="Also extract distinct four-pack player-load layouts for AC2_PACK_REPLAY")
    args = parser.parse_args()
    if args.pack_output and args.pack_output.resolve() == args.output.resolve():
        parser.error("Choose separate paths for inventory and pack reports")
    paths = []
    for path in args.input:
        if path.is_dir():
            paths.extend(sorted(p for p in path.rglob("*") if p.suffix.lower() in {".elog", ".cap", ".pcap", ".pcapng", ".trc"}))
        else:
            paths.append(path)
    pack_cases = {} if args.pack_output else None
    result = audit(paths, pack_cases)
    if args.pack_output:
        if not pack_cases:
            raise SystemExit("No reviewed player-load pack layouts found")
        args.pack_output.write_text(json.dumps(list(pack_cases.values()), separators=(",", ":")), encoding="utf-8")
        print(f"Extracted {len(pack_cases)} distinct four-pack layouts")
    args.output.write_text(json.dumps(result, separators=(",", ":")), encoding="utf-8")
    print(json.dumps({k: v for k, v in result.items() if k != "cases"}, sort_keys=True))
    if not result["cases"] and not pack_cases:
        raise SystemExit("No inventory replay cases found")


if __name__ == "__main__":
    main()
