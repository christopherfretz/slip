#!/usr/bin/env python3
"""WP-495. List reported movers absent from all final edit subjects.

Use a matching slip binary and the store retained with the summary. An edit
of a use alone can name a subject. With --declarations also check the
verification walk for owned declarations still under the original namespace.
These are lower bounds. Direct names are capped per observer and file-local
unit IDs are not the raw keys stored by verification.
"""
import argparse
import json
import subprocess
from pathlib import Path


def missing_writes(summary, store, slip):
    def dump(path):
        return json.loads(subprocess.check_output([slip, "dump", path]))["sections"]

    movers = set(summary["sides"]["movers"])
    if not movers:
        return {}
    if not summary.get("overlay"):
        return {key: None for key in sorted(movers)}
    overlay = dump(store / "overlays" / (summary["overlay"] + ".ovly"))["overlay"]
    edit_id = overlay["edits"]
    if edit_id != summary["rounds"][-1]["edit_set_id"]:
        raise ValueError("published overlay and last round disagree on the edit set")
    sections = dump(store / "edits" / (edit_id + ".edts"))
    final = sections["set"]
    if final["plan"] != summary["plan"] or final["state"] != "accepted":
        raise ValueError("expected an accepted edit set for this plan")
    names = {s["id"]: s["display"] for s in final["subjects"]}
    for part in (final, sections.get("insertions", {})):
        for edit in part.get("edits", []):
            movers.difference_update(edit["subjects"])
    return {key: names.get(key) for key in sorted(movers)}


def direct_declarations(summary, store, slip):
    """Section 48 names each keyed, unkept declaration still in the source."""
    movers = set(summary["sides"]["movers"])
    direct = {}
    omitted = unkeyed = missing = 0
    if summary.get("overlay") and movers:
        last = summary["rounds"][-1]["publication"]["verify_round"]
        root = store / "shards" / summary["plan"] / f"verify.{last}"
        for unit in summary["units"]:
            observer = unit["observer"]
            path = root / (observer + ".shard")
            if not path.is_file():
                missing += 1
                continue
            sections = json.loads(subprocess.check_output([slip, "dump", path]))["sections"]
            if (sections["header"]["observer"] != observer
                    or int(sections["header"]["round"]) != int(last)
                    or sections.get("binding", {}).get("overlay") != summary["overlay"]):
                raise ValueError(f"not the published comparison: {path}")
            if "rule_use" not in sections:
                missing += 1
                continue
            uses = sections["rule_use"]
            omitted += int(uses["named_more"]["direct"])
            for row in uses["named"]:
                if row["how"] != "direct":
                    continue
                if not row["keyed"]:
                    unkeyed += 1
                elif row["key"] in movers:
                    direct[row["key"]] = row["name"]
    return {"direct_movers": len(direct), "direct_entities": dict(sorted(direct.items())),
            "omitted_direct": omitted, "unkeyed_direct": unkeyed, "missing_readers": missing}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("summary", type=Path)
    parser.add_argument("--store", type=Path, help="defaults to store beside the summary")
    parser.add_argument("--slip", default="slip")
    parser.add_argument("--declarations", action="store_true",
                        help="read terminal verify shards of a ladder run")
    args = parser.parse_args()
    summary = json.loads(args.summary.read_bytes())
    if args.declarations and not summary.get("site_ladders"):
        raise SystemExit("--declarations requires a ladder run (--site-ladders)")
    store = args.store or args.summary.parent / "store"
    missing = missing_writes(summary, store, args.slip)
    result = {"movers": len(summary["sides"]["movers"]),
              "no_write": len(missing), "entities": missing}
    if args.declarations:
        result.update(direct_declarations(summary, store, args.slip))
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
