import sys, json
# usage: apply.py <spec.json> <name>
spec = json.load(open(sys.argv[1]))[sys.argv[2]]
path = spec["file"]
s = open(path).read()
for old, new in spec["edits"]:
    n = s.count(old)
    if n != 1:
        print(f"APPLY-FAIL {sys.argv[2]}: pattern count {n}: {old[:60]!r}")
        sys.exit(2)
    s = s.replace(old, new)
open(path, "w").write(s)
print(f"applied {sys.argv[2]}")
