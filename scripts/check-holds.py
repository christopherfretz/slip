"""Read only the retained WP-465 artifact directory, one JSON line per key."""
import collections
import json
from pathlib import Path
import subprocess
import sys

if len(sys.argv) != 3:
    raise SystemExit("usage: python3 check-holds.py KEPT_DIRECTORY PATH_TO_SLIP")
root, slip = map(Path, sys.argv[1:])
summary = json.loads((root / "summary.json").read_bytes())
report = json.loads((root / "verify-report.json").read_bytes())
decl = json.loads(subprocess.check_output(
    [slip.resolve(), "dump", root / "declared.decl"]
))["sections"]["declared"]
kept = set(decl["kept"])
moved, stayed = (set(summary["sides"][field]) for field in ("movers", "stayers"))
names, why = {}, {}
for line in (root / "migrate-store/stay-explain.1").read_text().splitlines():
    rule, arm, name, key, *_ = line.split("\t")
    names[key] = name
    why[key] = rule + ":" + arm
ladder = summary["rounds"][0]["site_ladders"]
shared = set(ladder["shared_writes"])
counts = collections.Counter()
stale = collections.defaultdict(lambda: collections.defaultdict(set))
for row in report["agreement"]["stale"]:
    counts["unlisted_entities"] += row["entities_more"]
    for entity in row["entities"]:
        key = entity["key"]
        names.setdefault(key, entity.get("name"))
        stale[key][entity["how"]].add(row["observer"])
# Include the review key even if it has disappeared from all stale rows.
targets = set(stale) | {key for key, reason in why.items() if reason.startswith("-:")}
targets |= {key for key in moved | stayed | kept if key.startswith("b02643fc7b4f")}
targets |= {key for key, name in names.items() if "drop_begin" in (name or "")}
counts.update(moved=len(moved), stayed=len(stayed), kept=len(kept),
              stale_keys=len(stale), shared=len(shared), both_sides=len(moved & stayed))
for key in sorted(targets):
    finding = {how: len(ids) for how, ids in stale.get(key, {}).items()}
    rule = why.get(key)
    if rule and rule.startswith("-:"):
        counts[rule] += 1
        counts[rule + "_not_explicitly_kept"] += int(key not in kept)
        counts[rule + "_stale"] += bool(finding)
    if key not in moved and key not in stayed and finding:
        counts["stale_outside_sides"] += 1
    print(json.dumps(dict(key=key, name=names.get(key), cause=rule,
                          mover=key in moved, stayer=key in stayed, kept=key in kept,
                          shared=key in shared, stale=finding), sort_keys=True))
print(json.dumps(dict(counts, stop=summary["stop_reason"], judgments=summary["judge_rounds"],
                      publication=summary["rounds"][0]["publication"]), sort_keys=True), file=sys.stderr)
