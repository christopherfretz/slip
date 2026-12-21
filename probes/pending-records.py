#!/usr/bin/env python3
"""WP-553. Read a retained migration store, one JSON line per pending refutation.

python3 pending-records.py STORE /path/to/slip [--summary FILE]
Uses the exact verification shard's binding to select the overlay. The
default input ID and edit span lists cover the opener and its definition
files. Pass --all-inputs to include every file seen by that observer.
--all-judgments scans the summary's retained verification rounds instead.
It counts reader/round pairs with edits inside recorded macro definitions,
once per pair across both sides. This is a lower bound if applied groups
were not recorded. It does not detect rebinding to an unedited definition.
Output includes original paths. Keep it with the store.
"""
import argparse
import json
import re
import subprocess
import sys
from functools import lru_cache
from pathlib import Path


def identifier(value):
    if not isinstance(value, str) or not re.fullmatch("[0-9a-f]{64}", value):
        raise ValueError(f"invalid record id {value!r}")
    return value


def groups(blob):
    """Decode the section 52 blob as encoded in migrate_run/pending.rs."""
    pos = 0

    def uv():
        nonlocal pos
        value = 0
        for shift in range(0, 64, 7):
            byte = blob[pos]
            pos += 1
            value |= (byte & 127) << shift
            if byte < 128 and value < 1 << 64:
                return value
        raise ValueError("invalid unsigned integer")

    def string():
        nonlocal pos
        n = uv()
        pos += n
        if pos > len(blob):
            raise ValueError("short byte string")
        return blob[pos - n:pos].decode("utf-8", "surrogateescape")

    def span():
        return [string(), uv(), uv()]

    rows = []
    for _ in range(uv()):
        op, line, column, unknown = span(), uv(), uv(), uv()
        if unknown not in (0, 1):
            raise ValueError("invalid unknown flag")
        rows.append(dict(opener=op, line=line, column=column, unknown=bool(unknown),
                         causes=[string() for _ in range(uv())],
                         definitions=[span() for _ in range(uv())]))
    if pos != len(blob):
        raise ValueError("trailing bytes in section 52 blob")
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("store", type=Path)
    parser.add_argument("slip", type=Path)
    parser.add_argument("--summary", type=Path)
    parser.add_argument("--all-inputs", action="store_true")
    parser.add_argument("--all-judgments", action="store_true")
    args = parser.parse_args()
    store = args.store
    if not (store / "shards").is_dir() or not (store / "blobs").is_dir():
        parser.error(f"{store} is not a migration store. Pass the directory containing shards "
                     "and blobs, typically <kept dir>/migrate-store.")
    candidates = [p / n for p in (store.parent, store) for n in ("summary.json", "summary")]
    summary = args.summary or next((p for p in candidates if p.is_file()), None)
    if not summary:
        parser.error("specify --summary FILE when the summary is not beside the store")
    data = json.loads(summary.read_bytes())
    plan = identifier(data["plan"])
    if not (store / "shards" / plan / "map.0").is_dir():
        parser.error(f"no map.0 survey in {store} for plan {plan}. Check STORE and --summary.")
    rounds = {int(r["round"]): r for r in data["rounds"]}

    def dump(path):
        return json.loads(subprocess.check_output([args.slip.resolve(), "dump", path]))["sections"]

    def shard(phase, number, observer):
        path = store / "shards" / plan / f"{phase}.{number}" / f"{observer}.shard"
        sections = dump(path)
        h = sections["header"]
        if (h["observer"], h["phase"], int(h["round"])) != (observer, phase, number):
            raise ValueError(f"shard header mismatch at {path}")
        return sections

    @lru_cache(maxsize=1)
    def overlay_files(overlay):
        image = dump(store / "overlays" / f"{identifier(overlay)}.ovly")["overlay"]
        return {f["path"]: [[int(s[k]) for k in ("pre_lo", "pre_hi", "post_lo", "post_hi")]
                            for s in f.get("spans", [])] for f in image["files"]}

    def evidence(sections):
        sites = sections.get("pending_sites")
        rows = groups((store / "blobs" / identifier(sites)).read_bytes()) if sites else None
        counters = {c["name"]: c["value"] for c in sections.get("counters", [])
                    if c["name"] == "m4.survey.pending_applied" or
                    c["name"].startswith("digest.causes.") and "skipped" in c["name"]}
        return {"44": sections.get("ownership_pending"), "52": sites, "groups": rows,
                "skipped_counters": counters}

    def record(row):
        observer = identifier(row["observer"])
        gate = rounds[int(row["round"])]["publication"]
        verify = int(gate["verify_round"])
        pre = shard("map", 0, observer)
        post = shard("verify", verify, observer)
        binding = post["binding"]
        overlay = binding["overlay"]
        spans = overlay_files(overlay)
        before, after = evidence(pre), evidence(post)
        paths = {row["place"]["file"]}
        for side in (before, after):
            for g in side["groups"] or []:
                paths.add(g["opener"][0])
                paths.update(d[0] for d in g["definitions"])
        a, b = ({f["path"]: f["content"] for f in s["inputs"]} for s in (pre, post))
        all_paths = a.keys() | b.keys()
        changed = sorted(p for p in all_paths if a.get(p) != b.get(p))
        if args.all_inputs:
            paths.update(all_paths)
        return dict(refutation=row, verify_round=verify, overlay=overlay,
                    declared=binding["declared"], survey=before, judged=after,
                    inputs_changed=changed,
                    files={p: dict(pre=a.get(p), post=b.get(p), spans=spans.get(p, []))
                           for p in sorted(paths)})

    def all_judgments():
        # A seeded store may also hold abandoned runs. Follow only the
        # summary's comparison and terminal rounds for this plan.
        refs = set()
        for row in rounds.values():
            for step in (row.get("judge_passes") or []) + (row.get("site_ladders") or {}).get("blame", []):
                if step.get("verify_round") is not None:
                    refs.add(int(step["verify_round"]))
            gate = row.get("publication") or {}
            if gate.get("checked"):
                refs.add(int(gate["verify_round"]))
        if not refs:
            raise ValueError("no comparisons in the summary")
        observers = [identifier(row["observer"]) for row in data["units"]]
        before = {obs: evidence(shard("map", 0, obs)) for obs in observers}
        checked = errors = changed = gaps = 0
        for verify in sorted(refs):
            for obs in observers:
                try:
                    post = shard("verify", verify, obs)
                    after = evidence(post)
                    checked += 1
                    if not any(v["groups"] or v["44"] or v["skipped_counters"] for v in (before[obs], after)):
                        continue
                    binding = post["binding"]
                    overlay = binding["overlay"]
                    spans = overlay_files(overlay)
                    def touched(definitions, offset):
                        return [s for s in definitions for e in spans.get(s[0], [])
                                if e[offset] < s[2] and s[1] < e[offset + 1]]

                    def hits(side, offset):
                        return [dict(opener=g["opener"], definitions=d)
                                for g in side["groups"] or []
                                if (d := touched(g["definitions"], offset))]
                    old, new = before[obs], after
                    pre_hits, post_hits = hits(old, 0), hits(new, 2)
                    missing = [k for k, v in [("survey", old), ("judged", new)]
                               if not v["52"] and (v["44"] or v["skipped_counters"])]
                    changed += bool(pre_hits or post_hits)
                    gaps += bool(missing)
                    result = dict(verify_round=verify, observer=obs, overlay=overlay,
                                  declared=binding["declared"], status=post["outcome"]["status"],
                                  survey=old, judged=new, missing_sites=missing,
                                  changed_owned_macro_pre=pre_hits, changed_owned_macro_post=post_hits)
                except (KeyError, IndexError, OSError, ValueError, TypeError, subprocess.CalledProcessError) as exc:
                    errors += 1
                    result = dict(observer=obs, verify_round=verify, error=str(exc))
                print(json.dumps(result, separators=(",", ":")), flush=True)
        print(f"{checked} observer comparisons, {changed} with an edit intersecting a recorded macro "
              f"definition on either side, {gaps} explicit site gaps, {errors} unreadable", file=sys.stderr)
        return int(errors != 0)

    if args.all_judgments:
        return all_judgments()

    errors = total = 0
    for row in data["refutations"]:
        if row["cause"] != "ownership_pending":
            continue
        total += 1
        try:
            result = record(row)
        except (KeyError, IndexError, OSError, ValueError, TypeError, subprocess.CalledProcessError) as exc:
            result = dict(refutation=row, error=str(exc))
            errors += 1
        print(json.dumps(result, separators=(",", ":")), flush=True)
    print(f"{total} pending refutations, {errors} unreadable", file=sys.stderr)
    return int(errors != 0)


if __name__ == "__main__":
    sys.exit(main())
