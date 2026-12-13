#!/usr/bin/env python3
"""Attribute judged M1 rejections to exact ranges in the accepted edit set."""

import argparse
from collections import Counter, defaultdict
from dataclasses import asdict, dataclass
from functools import lru_cache
import gzip
import json
from pathlib import Path
import posixpath
import re
import subprocess

FORCE = re.compile(r"f[1-5]\.[a-zA-Z0-9_.-]+\Z")
DIGEST = re.compile(r"[a-f0-9]{64}\Z")
ERROR = re.compile(r"^(.+?):(\d+):(\d+):\s*(?:fatal )?error: (.+)$")
LINE_DIRECTIVE = re.compile(rb"^[ \t]*#[ \t]*(?:line\b|[0-9])", re.MULTILINE)
MISMATCHES = {"changed", "removed", "added", "derived_changed", "derived_only_pre", "derived_only_post"}
REJECTED = {"verify_rejected", "clang_rejected", "wrong"}


def existing(path):
    if path.is_file():
        return path
    compressed = path.with_name(path.name + ".gz")
    return compressed if compressed.is_file() else None


def load(path):
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", encoding="utf-8") as stream:
        return json.load(stream)


def dump(slip, path):
    return json.loads(subprocess.run([slip, "dump", path], check=True, stdout=subprocess.PIPE).stdout)


def need(condition, message):
    if not condition:
        raise ValueError(message)


def digest(value):
    need(isinstance(value, str) and DIGEST.fullmatch(value), f"invalid digest {value!r}")
    return value


class Paths:
    def __init__(self, rules):
        self.rules = {}
        for rule in rules:
            origin, sep, dest = rule.partition("=")
            need(sep and origin and dest, f"expected FROM=TO for {rule!r}")
            origin = posixpath.normpath(origin)
            need(origin not in self.rules, f"duplicate prefix {origin!r}")
            self.rules[origin] = posixpath.normpath(dest)
        self.prefixes = sorted(self.rules, key=len, reverse=True)

    def __call__(self, value):
        if isinstance(value, dict):
            value = bytes.fromhex(value["hex"]).decode("utf-8", errors="surrogateescape")
        if not value:
            return ""
        path = posixpath.normpath(value)
        for prefix in self.prefixes:
            if path == prefix:
                return self.rules[prefix]
            leader = prefix.rstrip("/") + "/"
            if path.startswith(leader):
                return posixpath.join(self.rules[prefix], path[len(leader):])
        return path


@dataclass(frozen=True, order=True)
class Range:
    path: str
    lo: int
    hi: int

    def __post_init__(self):
        need(bool(self.path) and 0 <= self.lo <= self.hi, f"invalid range {self}")


def intersects(left, right):
    if left.path != right.path:
        return False
    if left.lo == left.hi:
        return left.lo == right.lo if right.lo == right.hi else right.lo <= left.lo < right.hi
    if right.lo == right.hi:
        return left.lo <= right.lo < left.hi
    return max(left.lo, right.lo) < min(left.hi, right.hi)


class Geometry:
    def __init__(self, document, changed, paths, stores, pre_from_source=False):
        self.paths = paths
        self.changed = changed
        self.stores = stores
        self.pre_from_source = pre_from_source
        self.files = {}
        if document:
            need(document["kind"] == "OVLY", "expected slip dump of an overlay")
            self.overlay = document["sections"]["overlay"]
            for file in self.overlay["files"]:
                path = paths(file["path"])
                need(path not in self.files, f"overlapping path aliases for overlay file {path}")
                self.files[path] = file
            need(changed <= self.files.keys(), "summary changed files are absent from the overlay")
        else:
            self.overlay = None

    def project(self, site):
        """Yield exact post ranges from unchanged gaps and fully covered edits."""
        file = self.files.get(site.path)
        if file is None:
            if site.path not in self.changed:
                yield site, "unchanged_file"
            return
        if file["pre"] == file["post"]:
            yield site, "identical_image"
            return
        spans = file.get("spans")
        if not spans or site.hi > file["pre"]["size"]:
            return
        pre, post = 0, 0
        for span in [*spans, {
            "pre_lo": file["pre"]["size"], "pre_hi": file["pre"]["size"],
            "post_lo": file["post"]["size"], "post_hi": file["post"]["size"],
        }]:
            before, after = span["pre_lo"], span["post_lo"]
            lo, hi = max(pre, site.lo), min(before, site.hi)
            point_in_gap = site.lo == site.hi and pre <= site.lo < before
            if before - pre == after - post and (lo < hi or point_in_gap):
                yield Range(site.path, lo + post - pre, hi + post - pre), "applied_unchanged_gap"
            pre, post = span["pre_hi"], span["post_hi"]
            if site.lo <= before <= pre <= site.hi and after < post:
                # An insertion merely adjacent to a non-empty site is separate.
                if before < pre or site.lo == site.hi == before:
                    yield Range(site.path, after, post), "covered_applied_edit"

    @lru_cache(maxsize=256)
    def source(self, path, side):
        source = Path(path)
        if path in self.files:
            image = self.files[path][side]
            for store in self.stores:
                blob = store / "blobs" / digest(image["content"])
                if blob.is_file():
                    data = blob.read_bytes()
                    need(len(data) == image["size"], f"wrong blob size for {blob}")
                    return data
            if side == "pre" and self.pre_from_source and source.is_absolute() and source.is_file():
                data = source.read_bytes()
                need(len(data) == image["size"], f"wrong frozen pre-image size for {path}")
                return data
        elif path not in self.changed and source.is_absolute() and source.is_file():
            return source.read_bytes()
        return None

    @lru_cache(maxsize=256)
    def lines(self, path, side):
        data = self.source(path, side)
        if data is None:
            return None
        starts = [0]
        for match in re.finditer(b"\n", data):
            starts.append(match.end())
        return starts

    def offset(self, path, side, line, column):
        starts = self.lines(path, side)
        if not starts or not (0 < line <= len(starts) and column > 0):
            return None
        pos = starts[line - 1] + column - 1
        data = self.source(path, side)
        end = starts[line] - 1 if line < len(starts) else len(data)
        return pos if pos < end else None

    def spelling(self, index):
        if self.overlay is None:
            return None
        spellings = self.overlay["spellings"]
        if not 0 <= index < len(spellings):
            return None  # Head obligations record an end, not a byte range.
        row = spellings[index]
        return Range(self.paths(self.overlay["files"][row["file"]]["path"]), row["lo"], row["hi"])


@dataclass(frozen=True)
class Place:
    side: str
    span: Range


def locate(geometry, side, row):
    path = geometry.paths(row.get("file", ""))
    if not path:
        return None
    offset = geometry.offset(path, side, row["line"], row["column"])
    return Place(side, Range(path, offset, offset)) if offset is not None else None


def findings(rows, geometry):
    for row in rows:
        if row["kind"] not in MISMATCHES:
            continue
        where = row.get("where") or {}
        locations = [
            locate(geometry, side, where[side])
            for side in ("pre", "post") if where.get(side)
        ]
        yield row["kind"], row.get("name", ""), row.get("key"), locations


def read_shard(args, report, observer):
    if args.shard_dumps:
        path = existing(args.shard_dumps / f"{observer}.json")
        if path:
            return load(path)
    if args.slip:
        root = args.run / "verify-store" / "shards"
        shard = root / digest(report["plan"]) / f"verify.{int(report['round'])}" / f"{observer}.shard"
        if shard.is_file():
            return dump(args.slip, shard)
    return None


def forced_records(args, summary, accepted, stores):
    round_path = existing(args.run / "rounds" / f"round-{accepted['round']}.json")
    round_doc = load(round_path) if round_path else accepted
    edits = digest(accepted["edit_set_id"])
    need(round_doc["round"] == accepted["round"] and round_doc["edit_set_id"] == edits
         and round_doc["edit_set_state"] == "accepted",
         "forced-site JSON does not describe the accepted edit set")
    if "forced_sites" in round_doc:
        return round_doc["forced_sites"], "accepted_round"
    if args.slip:
        for store in stores:
            path = store / "edits" / f"{edits}.edts"
            if not path.is_file():
                continue
            document = dump(args.slip, path)
            need(document["kind"] == "EDTS", "expected slip dump of an edit set")
            edit_set = document["sections"]["set"]
            need(edit_set["state"] == "accepted" and edit_set["plan"] == summary["plan"]
                 and edit_set["round"] == accepted["round"],
                 "kept EDTS does not describe the accepted round")
            rows = []
            for entry in edit_set["reports"]:
                report = entry["report"]
                message = report["message"]
                if not message.startswith("probe m1 "):
                    continue
                place = report["place"]
                need(not report["attached"] and place is not None, f"invalid forced EDTS report {report}")
                rows.append({
                    "path": edit_set["files"][place["file"]]["path"],
                    "lo": place["lo"], "hi": place["hi"], "class": message,
                })
            if rows:
                return rows, "accepted_edts"
    raise ValueError("accepted round has neither forced_sites instrumentation nor forced EDTS notes")


def verify_items(args, observer, report, geometry, unique_main):
    shard = read_shard(args, report, observer)
    if shard:
        need(shard["kind"] == "SHRD", f"{observer}: expected verify shard")
        sections = shard["sections"]
        need(sections["header"] == {"observer": observer, "phase": "verify", "round": report["round"]},
             f"{observer}: shard header disagrees with verify report")
        binding = sections["binding"]
        need(binding["overlay"] == report["overlay"] and binding["declared"] == report["declared"],
             f"{observer}: shard image disagrees with verify report")
        yield from findings(sections.get("verdict", {}).get("findings", []), geometry)
        for failure in sections.get("spellings", {}).get("failed", []):
            site = geometry.spelling(failure["index"])
            yield "spelling_denotes_other", failure["name"], None, [Place("post", site) if site else None]
        return
    # The folded group may choose a location from an observer other than "first".
    groups = [row for row in report["findings"]["groups"] if row["observers"] == 1
              and unique_main.get(geometry.paths(row["first"])) == observer]
    yield from findings(groups, geometry)
    for row in report.get("spellings", {}).get("failed", []):
        if (row["why"] == "denotes_other" and row["observers"] == 1 and "lo" in row
                and unique_main.get(geometry.paths(row["first"])) == observer):
            site = Range(geometry.paths(row["file"]), row["lo"], row["hi"])
            yield "spelling_denotes_other", row["name"], row["key"], [Place("post", site)]


def clang_items(observer, cause, clang, geometry, reported_is_physical):
    if observer in clang:
        for item in clang[observer]:
            site = Range(geometry.paths(item["path"]), item["lo"], item["hi"])
            yield "clang_physical", item.get("message", ""), None, [Place("post", site)]
        return
    match = ERROR.fullmatch((cause or "").removeprefix("verified_by_outcome:"))
    if match:
        path, line, column, text = match.groups()
        row = {"file": path, "line": int(line), "column": int(column)}
        data = geometry.source(geometry.paths(path), "post")
        location = None
        if reported_is_physical and data is not None and not LINE_DIRECTIVE.search(data):
            location = locate(geometry, "post", row)
        yield "clang_diagnostic", text, None, [location]


def count_sites(sites, selected):
    classes = sorted({label for group in sites.values() for label in group})
    categories = sorted({label.split(".", 1)[0] for label in classes})
    return {
        "distinct_sites": len(selected),
        "by_class": {label: sum(label in sites[site] for site in selected) for label in classes},
        "by_force": {
            category: sum(any(label.startswith(category + ".") for label in sites[site]) for site in selected)
            for category in categories
        },
    }


def round_summary(rounds):
    keys = ("round", "movers", "stayers", "pins_added", "pins_total", "edit_set_state", "sites_by_reason")
    return [{key: row.get(key) for key in keys} for row in rounds]


def attribute(args):
    paths = Paths(args.path_map)
    summary = load(existing(args.run / "summary.json") or args.run / "summary.json")
    result = load(args.result)
    overlay_id = summary.get("overlay")
    rounds = summary["rounds"]
    result_rounds = result["rounds"]
    need([(r["round"], r["basis_id"], r["edit_set_id"]) for r in result_rounds]
         == [(r["round"], r["basis_id"], r["edit_set_id"]) for r in rounds],
         "result and summary have different rounds or basis/edit-set ids")
    out = {
        "schema": "slip.m1.attribution.v1", "result_totals": result["totals"], "rounds": round_summary(rounds),
        "stop_reason": summary["stop_reason"], "plan_state": summary["plan_state"],
        "stayer_census": summary.get("stayer_census"), "overlay": overlay_id,
    }
    if not overlay_id:
        return out | {"status": "no_accepted_overlay"}
    digest(overlay_id)
    stores = [args.run / "migrate-store", args.run / "verify-store", args.run / "store"]
    overlay = load(args.overlay_dump) if args.overlay_dump else None
    if overlay is None and args.slip:
        for store in stores:
            path = store / "overlays" / f"{overlay_id}.ovly"
            if path.is_file():
                overlay = dump(args.slip, path)
                break
    geometry = Geometry(overlay, {paths(path) for path in summary["changed_files"]}, paths, stores,
                        args.pre_from_source)
    edits = geometry.overlay["edits"] if geometry.overlay else rounds[-1]["edit_set_id"]
    accepted, = [row for row in rounds if row["edit_set_id"] == edits and row["edit_set_state"] == "accepted"]
    records, forced_source = forced_records(args, summary, accepted, stores)
    sites = defaultdict(set)
    index = defaultdict(list)
    for row in records:
        label = row["class"].removeprefix("probe m1 ")
        need(FORCE.fullmatch(label), f"unknown forced-site class {label!r}")
        sites[Range(paths(row["path"]), row["lo"], row["hi"])].add(label)
    for site in sites:
        index["pre", site.path].append((site, site, "original_range"))
        for post, method in geometry.project(site):
            index["post", post.path].append((post, site, method))

    summary_units = {digest(unit["observer"]): paths(unit["main_path"]) for unit in summary["units"]}
    result_units = {digest(unit["observer"]): unit for unit in result["units"]}
    need(len(summary_units) == len(summary["units"]) and len(result_units) == len(result["units"]),
         "duplicate unit observer")
    need(result_units.keys() == summary_units.keys(), "result and summary have different observers")
    mains = Counter(summary_units.values())
    unique_main = {main: observer for observer, main in summary_units.items() if mains[main] == 1}
    report_path = args.verify_report or existing(args.run / "verify-report.json")
    report = load(report_path) if report_path else None
    if report:
        need(report["report"] == "slip.verify.v1" and report.get("overlay") == overlay_id,
             "verify report does not describe the accepted overlay")
    clang = {}
    if args.clang_diagnostics:
        evidence = load(args.clang_diagnostics)
        need(evidence["overlay"] == overlay_id, "Clang diagnostics do not describe the accepted overlay")
        for unit in evidence["units"]:
            observer = digest(unit["observer"])
            need(observer in result_units and observer not in clang, f"unexpected Clang observer {observer}")
            clang[observer] = unit["diagnostics"]

    def analyze(observer, unit):
        outcome, main = unit["outcome"], summary_units[observer]
        if outcome == "verify_rejected":
            evidence = verify_items(args, observer, report, geometry, unique_main) if report else ()
        else:
            reported_is_physical = args.clang_text_is_physical and summary.get("line_directives") == 0
            evidence = clang_items(observer, unit.get("cause"), clang, geometry, reported_is_physical)
        hits = []
        unsuitable = Counter()
        matched = set()
        for kind, message, key, locations in evidence:
            candidates = defaultdict(set)
            present = [place for place in locations if place]
            for place in present:
                for span, site, method in index[place.side, place.span.path]:
                    if intersects(place.span, span):
                        candidates[site].add((place.side, method))
            if len(candidates) == 1:
                site, methods = candidates.popitem()
                matched.add(site)
                hits.append({
                    "site": asdict(site), "classes": sorted(sites[site]), "kind": kind, "message": message,
                    "key": key, "locations": [asdict(place) for place in present],
                    "confidence": "direct_geometry", "methods": sorted(methods),
                })
            elif not present:
                unsuitable["unlocated_or_no_image_bytes"] += 1
            elif not candidates:
                unsuitable["no_intersecting_forced_range"] += 1
            else:
                unsuitable["multiple_intersecting_forced_ranges"] += 1
        if not hits and not unsuitable:
            unsuitable["no_observer_specific_located_rejection"] += 1
        return matched, {
            "observer": observer, "main": main, "outcome": outcome, "cause": unit.get("cause"),
            "matches": hits, "other_evidence": dict(unsuitable),
        }

    matched = set()
    attributed, unattributed = [], []
    rejected = (u for u in result_units.values() if u["outcome"] in REJECTED)
    for unit in sorted(rejected, key=lambda u: u["observer"]):
        found, details = analyze(unit["observer"], unit)
        matched.update(found)
        (attributed if found else unattributed).append(details)
    return out | {
        "status": "attributed_lower_bound",
        "accepted_round": accepted["round"], "edit_set": edits, "forced_source": forced_source,
        "overlay_geometry_available": overlay is not None, "verify_report_available": report is not None,
        "accepted_forced": count_sites(sites, set(sites)), "associated_forced": count_sites(sites, matched),
        "associated_sites": [asdict(site) | {"classes": sorted(sites[site])} for site in sorted(matched)],
        "attributed_observers": attributed, "unattributed_observers": unattributed,
        "unattributed_by_outcome": dict(Counter(unit["outcome"] for unit in unattributed)),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path, help="kept xtask run directory")
    parser.add_argument("--result", type=Path, required=True, help="xtask corpus result JSON")
    parser.add_argument("--slip", help="binary for dumping kept OVLY and verify SHRD objects")
    parser.add_argument("--overlay-dump", type=Path, help="existing `slip dump ...ovly` JSON")
    parser.add_argument("--shard-dumps", type=Path, help="directory of `<observer>.json` verify shard dumps")
    parser.add_argument("--verify-report", type=Path, help="override the kept verify-report.json")
    parser.add_argument("--clang-diagnostics", type=Path, help="optional bound physical Clang diagnostic ranges")
    parser.add_argument("--clang-text-is-physical", action="store_true",
                        help="use result cause coordinates when independently confirmed physical")
    parser.add_argument("--pre-from-source", action="store_true",
                        help="allow the exact frozen checkout to supply missing pre-image blobs")
    parser.add_argument("--path-map", action="append", default=[], metavar="FROM=TO",
                        help="exact component prefix substitution, longest prefix wins")
    args = parser.parse_args()
    try:
        print(json.dumps(attribute(args), sort_keys=True, indent=2))
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as error:
        parser.exit(2, f"attribute.py: {error}\n")


if __name__ == "__main__":
    main()
