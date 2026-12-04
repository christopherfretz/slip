"""mutate.py <worktree> <file> <id> : apply mutant <id> from MUTANTS to <file>, print sha before/after."""
import hashlib, sys, pathlib, json
wt, rel, mid = sys.argv[1:4]
M = json.load(open(pathlib.Path(__file__).with_name("mutants.json")))
m = M[mid]
p = pathlib.Path(wt) / m["file"]
t = p.read_text()
before = hashlib.sha256(t.encode()).hexdigest()
n = t.count(m["old"])
if n != 1:
    sys.exit(f"{mid}: `old` occurs {n} times")
t2 = t.replace(m["old"], m["new"])
p.write_text(t2)
print(before, hashlib.sha256(t2.encode()).hexdigest())
