import csv
from collections import defaultdict
from pathlib import Path
import sys


pins_path, traces_path, coverage_path = map(Path, sys.argv[1:])
coverage = [line.split("\t") for line in coverage_path.read_text().splitlines()]
planned = [row for row in coverage if row[0] == "planned"]
assert len(planned) == 1
checked = {(int(row[1]), row[2]) for row in coverage if row[0] == "checked"}
assert len(checked) == int(planned[0][1]), "incomplete replay"

evidence = defaultdict(lambda: defaultdict(set))
for round_number, observer in sorted(checked):
    path = traces_path / f"round-{round_number}" / f"{observer}.trace"
    for line in path.read_text().splitlines():
        if line.startswith("dependent-site\t"):
            _, name, lo, hi, gate, result = line.split("\t", 5)
            evidence[(round_number, name, lo, hi)][observer].add((gate, result))

with pins_path.open() as stream:
    pins = list(csv.DictReader(stream, delimiter="\t"))
assert len({row["key"] for row in pins}) == 271
unkeyable = set()
before_query = set()
out = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
out.writerow(("key", "entity", "round", "file", "lo", "hi", "reason", "observer", "result"))
for pin in pins:
    site = (int(pin["round"]), pin["path"], pin["lo"], pin["hi"])
    for observer, traced in evidence[site].items():
        if any(gate in ("whole", "partial") and result.startswith('"Err(Unkeyable(')
               for gate, result in traced):
            unkeyable.add(pin["key"])
            out.writerow((pin["key"], pin["name"], *site, pin["reason"], observer, "Unkeyable"))
        elif any(gate == "dependent_binding" for gate, _ in traced):
            before_query.add(pin["key"])
            out.writerow((pin["key"], pin["name"], *site, pin["reason"], observer, "other dependent gate"))

print(f"{len(unkeyable)} / 271 adopted keys had a matching typed Unkeyable observation",
      file=sys.stderr)
print(f"{len(before_query - unkeyable)} further keys reached a different dependent gate",
      file=sys.stderr)
