"""Prepare the reviewed Human intro events for the optional bridge replay test."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "AC2E/emulator/tools"))
from capture_packets import reassemble


# Ordinals in the January 22 retail session, after UDP fragment reassembly.
# Keep only the tutorial interactions; the original capture stays external.
CAPTURE_SHA256 = "5a53b1c9ac8c50b0d6cf8aaf318d5efb9e5b4e97121dcf2e199c047b108ae407"
EVENTS = {
    417: "digger", 419: "scout", 824: "hunt", 1040: "corpse", 1055: "open", 1059: "contents",
    1062: "tool", 1067: "take", 1074: "remove_digger", 1078: "hand_in_objective", 1080: "pickup_result",
    1082: "close", 1084: "closed",
    1315: "portal", 1354: "give", 1362: "gift_result", 1363: "scout_reply",
    1369: "reward_one", 1371: "reward_two", 1374: "reward_three", 1380: "scout_skill_credit", 1391: "sentinel_objective",
    1888: "sentinel_corpse", 1904: "open_sentinel", 1908: "sentinel_contents",
    1911: "glyph", 1915: "take_glyph", 1937: "portal_objective", 1938: "glyph_acquired",
    1942: "close_sentinel", 1944: "sentinel_closed",
    2286: "use_glyph", 2307: "advance_scout_objective", 2308: "vault_landing",
    2309: "remove_glyph", 2310: "glyph_result", 2313: "shard",
    2315: "advance_scout", 2346: "talk_to_advance_scout", 2355: "advance_skill_credit", 2363: "shard_objective",
    2619: "use_shard", 2636: "story", 2650: "outdoor_landing", 2654: "completed",
    2658: "shard_result", 2679: "story_done",
}


# December 3, 2005 quest-item loot, through the external container window.
LOOT_2005_SHA256 = "a1eeb9fe071bd4d2f1a1a88e699f4ca11445f95cb2701af1136ff637a8321799"
LOOT_2005_EVENTS = {
    116: "older_open", 149: "older_player", 157: "older_contents",
    187: "older_close", 189: "older_closed",
}


def extract(path, digest, ordinals):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Unexpected recording: {path.name}")
    issues = Counter()
    events = {ordinals[i]: list(message.data) for i, message in enumerate(reassemble(data, issues))
              if i in ordinals}
    if issues or len(events) != len(ordinals):
        raise ValueError(f"Incomplete replay from {path.name} ({len(events)} events, {issues})")
    return events


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--loot-2005", type=Path, help="Also replay quest.step.begin.brief.fight.item.loot.msgbox.elog")
    args = parser.parse_args()
    try:
        events = extract(args.capture, CAPTURE_SHA256, EVENTS)
        if args.loot_2005:
            events.update(extract(args.loot_2005, LOOT_2005_SHA256, LOOT_2005_EVENTS))
    except ValueError as error:
        parser.error(str(error))
    args.output.write_text(json.dumps(events), encoding="utf-8")


if __name__ == "__main__":
    main()
