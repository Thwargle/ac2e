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


def audit(paths):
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
    args = parser.parse_args()
    paths = []
    for path in args.input:
        if path.is_dir():
            paths.extend(sorted(p for p in path.rglob("*") if p.suffix.lower() in {".elog", ".cap", ".pcap", ".pcapng", ".trc"}))
        else:
            paths.append(path)
    result = audit(paths)
    args.output.write_text(json.dumps(result, separators=(",", ":")), encoding="utf-8")
    print(json.dumps({k: v for k, v in result.items() if k != "cases"}, sort_keys=True))
    if not result["cases"]:
        raise SystemExit("No inventory replay cases found")


if __name__ == "__main__":
    main()
