import argparse
import csv
import json
import re
from collections import Counter, defaultdict, deque
from pathlib import Path


KEY = r"[0-9a-f]{64}"


def path_display(path):
    for marker in ("/llvm/src/llvm/", "/llvm-project/llvm/", "/src/llvm/"):
        if marker in path:
            return "llvm/" + path.split(marker, 1)[1]
    return path


def read_stay(path):
    stayers = {}
    for line in path.read_text().splitlines():
        fields = line.split("\t")
        if len(fields) != 6:
            continue
        rule, arm, name, key, via, at = fields
        if not re.fullmatch(KEY, key):
            continue
        assert key not in stayers, (path, key)
        via_count, links = via.removeprefix("via=").split(":", 1)
        parents = tuple(re.findall(rf"(?:=|^|;)({KEY})(?=;|$)", links))
        assert len(parents) <= int(via_count), (key, via)
        stayers[key] = (rule, arm, name, parents, int(via_count), at.removeprefix("at="))
    return stayers


def read_pins(store, rounds):
    joined = {}
    recorded_sites = {}
    for round_info in rounds:
        number = round_info["round"]
        offered = {}
        for line in (store / f"pins-explain.{number}").read_text().splitlines():
            fields = line.split("\t")
            if fields[0] == "pin":
                _, key, count, classes = fields
                offered[key] = (int(count.removeprefix("sites=")),
                                tuple(sorted(classes.removeprefix("classes=").split(","))))
            elif fields[0] == "site":
                _, cause, reason, path, lo, hi, _, _, _, _, _, spelling = fields
                kind = reason if cause == "site_refused" else cause
                site = (number, kind, path, lo, hi)
                recorded_sites.setdefault(site, set()).update(spelling.removeprefix("spell=").split(","))
        added = round_info["pins_added"]
        if added:
            new_keys = offered.keys() - joined.keys()
            assert len(new_keys) == added, (number, added, len(new_keys))
            for key in new_keys:
                joined[key] = (number, *offered[key])
        assert len(joined) == round_info["pins_total"], number
    return joined, recorded_sites


def root_sites(path, joined, recorded_sites):
    rows = defaultdict(set)
    by_path_suffix = defaultdict(set)
    for number, kind, file, lo, hi in recorded_sites:
        suffix = (number, kind, path_display(file), lo, hi)
        by_path_suffix[suffix].add((number, kind, file, lo, hi))
    for line in path.read_text().splitlines():
        number, key, kind, file, lo, hi = line.split("\t")
        number = int(number)
        if key not in joined or number != joined[key][0] or kind not in joined[key][2]:
            continue
        suffix = (number, kind, path_display(file), lo, hi)
        candidates = by_path_suffix.get(suffix, ())
        if len(candidates) != 1:
            continue
        (matched,) = candidates
        spelling = tuple(sorted(code for code in recorded_sites[matched] if code))
        rows[key].add((kind, suffix[2], lo, hi, spelling))
    return rows


def trace(stayers, pins):
    evidence = defaultdict(set)
    dependents = defaultdict(set)
    for key, (rule, arm, _, parents, via_count, _) in stayers.items():
        if key in pins:
            evidence[key].add(("pin", key))
        for parent in parents:
            dependents[parent].add(key)
            if parent not in stayers:
                evidence[parent].add(("missing parent", parent))
        if len(parents) < via_count:
            evidence[key].add(("truncated witnesses", key))
        if not parents and not via_count and key not in pins:
            evidence[key].add((f"{rule}:{arm}", key))
    work = deque(evidence)
    while work:
        root = work.popleft()
        for child in dependents[root]:
            unseen = evidence[root] - evidence[child]
            if unseen:
                evidence[child].update(unseen)
                work.append(child)
    return evidence


def summarise(stayers, evidence, joined, sites):
    sole, shared, unresolved = Counter(), Counter(), Counter()
    totals = Counter()
    roots = defaultdict(set)
    for key in stayers:
        found = evidence[key]
        pins = {root for kind, root in found if kind == "pin"}
        incomplete = sum(kind in ("missing parent", "truncated witnesses") for kind, _ in found)
        totals["stayers"] += 1
        totals["reaches_pin"] += bool(pins)
        totals["no_terminal"] += not found
        totals["incomplete_paths"] += bool(incomplete)
        totals["reaches_multiple_terminals"] += len(found) > 1
        for pin in pins:
            roots[pin].add(key)
            if len(found) - incomplete > 1:
                shared[pin] += 1
            elif incomplete:
                unresolved[pin] += 1
            else:
                sole[pin] += 1
    ranked = sorted(joined, key=lambda key: (-sole[key], -shared[key], -len(roots[key]), key))
    return totals, ranked, sole, shared, unresolved, roots


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("extract", type=Path)
    args = parser.parse_args()
    data = args.extract
    summary = json.loads((data / "summary.json").read_text())
    rounds = summary["rounds"]
    store = data / "migrate-store"
    stayers = read_stay(store / f"stay-explain.{rounds[-1]['round']}")
    assert set(stayers) == set(summary["sides"]["stayers"])
    joined, witnessed = read_pins(store, rounds)
    sites = root_sites(data / "pin-sites.tsv", joined, witnessed)
    evidence = trace(stayers, joined)
    totals, ranked, sole, shared, unresolved, roots = summarise(stayers, evidence, joined, sites)
    print(json.dumps({**totals, "joined_pins": len(joined), "pins_with_sites": len(sites)}, sort_keys=True))
    with (data / "root-census.tsv").open("w") as target:
        writer = csv.writer(target, delimiter="\t", lineterminator="\n")
        writer.writerow(["rank", "key", "name", "recorded_sole", "recorded_shared", "incomplete",
                         "total", "join_round", "classes", "pin_sites", "total_reported_sites"])
        for rank, root in enumerate(ranked, 1):
            number, count, classes = joined[root]
            _, _, name, _, _, _ = stayers.get(root, (None, None, "", None, None, None))
            row_sites = sorted(sites[root])
            writer.writerow([rank, root, name, sole[root], shared[root], unresolved[root],
                             len(roots[root]), number, ",".join(classes), json.dumps(row_sites), count])
    with (data / "stayer-roots.json").open("w") as target:
        json.dump({key: sorted(evidence[key]) for key in sorted(stayers)}, target, indent=2)
        target.write("\n")


if __name__ == "__main__":
    main()
