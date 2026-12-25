#!/usr/bin/env python3
"""sites.py <slip> <store> <rows> <image id or prefix> <work dir> [<unused round>]
Where the differing rows of one kept image happened (WP-799 count). Runs `slip verify` on the kept original and image, only for the
readers whose rows the rows file lists with a difference. Writes shards of one unused round into <store>: give it a copy, or accept that.
"""
import collections, glob, json, os, subprocess, sys
slip, store, rows, image, work = sys.argv[1:6]
rnd = sys.argv[6] if len(sys.argv) > 6 else "7990"
os.makedirs(work, exist_ok=True)
rec = [o for o in map(json.loads, open(rows)) if "rows" in o and o["image"].startswith(image)]
assert rec, "no rows of that image"
image, at = rec[0]["image"], rec[0]["round"]
diff = {}
for o in rec:
    for r in o["rows"]:
        if not r["equal"]: diff[(o["reader"], r["key"])] = r
readers = sorted({r for r, _ in diff})
keys = os.path.join(work, "keys"); out = os.path.join(work, "sites.tsv")
open(keys, "w").write("\n".join(sorted({k for _, k in diff})) + "\n"); open(out, "w").close()
# The declared changes of that judgment: the id its stored verdicts hold.
decl = {bytes.fromhex(os.path.basename(p)[:-5]): p for p in glob.glob(store + "/declared/*.decl")}
shard_dir, = glob.glob(f"{store}/shards/*/verify.{at}")
found = {p for f in glob.glob(shard_dir + "/*.shard") for b in [open(f, "rb").read()] for d, p in decl.items() if d in b}
assert len(found) == 1, f"declared changes: {found}"
plan = os.path.basename(os.path.dirname(shard_dir))
env = {k: v for k, v in os.environ.items() if k not in ("MAKEFLAGS", "CARGO_MAKEFLAGS", "TM_JOBSERVER_FIFO", "SLIP_JOBSERVER_FIFO")}
env.update(SLIP_SITE_KEYS=keys, SLIP_SITE_OUT=out, SLIP_HARNESS="1")
cmd = [slip, "verify", "--plan", plan, "--round", rnd, "--declared", found.pop(), "--overlay", image, "--store", store, "-j", "4"]
for r in readers: cmd += ["--only", r]
log = open(os.path.join(work, "log"), "w"); print(" ".join(cmd), file=log, flush=True)
rc = subprocess.run(cmd, env=env, stdout=log, stderr=log).returncode
# rc 1 (findings) is expected.
emitted = {o["reader"]: set(o["emitted"]) for o in rec}
sites = collections.defaultdict(list); walked = set()
for l in open(out):
    f = l.rstrip("\n").split("\t")
    if f[2] == "walked": walked.add((f[0], f[1])); continue
    sites[(f[1], f[2])].append(f)
def cls(f):
    place, kind, name, symbol, use = f[5], f[7], f[8], f[9], f[10]
    # This mark alone says that the linked places select no function, not that one is missing (spec/ast.md, the marks, point 6).
    if place.startswith("incomplete:UnrecordedSelection"): return None
    if place.startswith(("incomplete", "noplace", "sentinel")): return "c: no site (" + place.split(":")[0] + ":" + place.split(":")[1].split(" ")[0] + ")" if ":" in place else "c: no site"
    if symbol == "templated": return "template definition, " + use.split(" ")[0]
    if kind == "UsingDirective": return "using directive, decided by the older nomination rule"
    if use == "no-entity" or symbol == "-": return "no function: " + kind
    if " Always(" in use: return "a: compiled here"
    if use.startswith("Used"): return "a: compiled here"
    if use.startswith("NotUsed"): return "b: not compiled here"
    return "c: use unknown"
total = collections.Counter(); per = collections.defaultdict(collections.Counter); kinds = collections.Counter()
detail = open(os.path.join(work, "rows.tsv"), "w")
for (reader, key), r in sorted(diff.items()):
    s = [f for (m, k), fs in sites.items() if k == key and os.path.basename(m) == os.path.basename(reader) for f in fs]
    c = " + ".join(sorted({cls(f) for f in s} - {None})) or "NOT PRINTED"
    total[c] += 1; per[reader][c] += 1; kinds[(r["kind"], c)] += 1
    print(reader, r["kind"], key, r["name"], c, len(s), sep="\t", file=detail)
print("exit", rc, "| walked", len(walked), "sides of", len(readers), "readers | differing rows", len(diff))
for t, c in total.most_common(): print(f"{c:5} {t}")
print()
for (k, t), c in kinds.most_common(): print(f"{c:5} {k:22} {t}")
print()
for r in readers: print(os.path.basename(r), dict(per[r]))
