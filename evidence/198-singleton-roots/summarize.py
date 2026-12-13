import csv
from collections import defaultdict
from pathlib import Path
import sys


IO = "add4c9c9391d0ffd9594591349739e812401f83973b01c577444ef4165daf616"
report, ledger, *typed_report = map(Path, sys.argv[1:])

releases = set()
counts = {}
held = defaultdict(set)
with report.open() as stream:
    for kind, root, key in csv.reader(stream, delimiter="\t"):
        if kind == "no_pins":
            releases.add(key)
        elif kind == "root":
            assert root not in counts
            counts[root] = int(key)
        elif kind == "alone":
            held[root].add(key)
        else:
            raise ValueError(kind)
assert len(counts) == 271
assert all(count == len(held[key]) for key, count in counts.items())
assert all(units <= releases for units in held.values())

pins = defaultdict(list)
with ledger.open() as stream:
    for row in csv.DictReader(stream, delimiter="\t"):
        pins[row["key"]].append(row)
assert pins.keys() == counts.keys()
unkeyable = set()
if typed_report:
    with typed_report[0].open() as stream:
        unkeyable = {
            row["key"] for row in csv.DictReader(stream, delimiter="\t")
            if row["result"] == "Unkeyable"
        }

io_roots = {root for root, units in held.items() if IO in units}
io_cohort = set().union(*(held[root] for root in io_roots))
assert IO in releases, "IO still stays without any refusal pins"
print(f"{len(releases)}/1494 baseline owned stayers move without pins", file=sys.stderr)
print(f"{len(io_roots)} singleton roots hold IO; their union holds {len(io_cohort)} owned units",
      file=sys.stderr)
out = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
out.writerow(("key", "name", "holds_io", "owned_held", "owned_held_in_io_union",
              "type_evidence", "adopted_sites"))
for key in sorted(counts, key=lambda key: (key not in io_roots, -len(held[key] & io_cohort), -counts[key], key)):
    sites = pins[key]
    sites_written = sorted({
        f"{row['round']}:{row['path']}:{row['lo']}-{row['hi']}:{row['reason']}:{row['spelling']}"
        for row in sites
    })
    out.writerow((key, sites[0]["name"], int(key in io_roots), counts[key],
                  len(held[key] & io_cohort),
                  "Unkeyable" if key in unkeyable else "",
                  "; ".join(sites_written)))
