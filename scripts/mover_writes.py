#!/usr/bin/env python3
"""WP-495. List reported movers absent from all final edit subjects.

Use a matching slip binary and the store retained with the summary. An edit
of a use alone can name a subject, so this is a lower bound on missed moves.
"""
import argparse
import json
import subprocess
from pathlib import Path


def missing_writes(summary, store, slip):
    def dump(path):
        return json.loads(subprocess.check_output([slip, "dump", path]))["sections"]

    movers = set(summary["sides"]["movers"])
    if not summary.get("overlay"):
        if movers:
            raise ValueError("no published overlay for reported movers")
        return {}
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("summary", type=Path)
    parser.add_argument("--store", type=Path, help="defaults to store beside the summary")
    parser.add_argument("--slip", default="slip")
    args = parser.parse_args()
    summary = json.loads(args.summary.read_bytes())
    store = args.store or args.summary.parent / "store"
    missing = missing_writes(summary, store, args.slip)
    print(json.dumps({"movers": len(summary["sides"]["movers"]),
                      "no_write": len(missing), "entities": missing}, indent=2))


if __name__ == "__main__":
    main()
