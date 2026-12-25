#!/usr/bin/env python3
"""THROWAWAY. What the front-end patch changes in each reader's rows.

rows_between.py [--any-plan] <slip A> <store A> <slip B> <store B> [<file:line>]

A is the run without the patch and B the one with it. Every verify round that
both stores have on the SAME image (each file's bytes) is compared; other rounds
are named and left out, because their rows answer for different texts. Per
reader: how many rows at <file:line> (default Hashing.h:366) are gone, then
every other row that is gone, new or of another kind. A row is its kind, name
and place, which image has it, counted. "only that place" is what a reader
should say.

Two tools give the same edits different plan ids, and then no round has a
partner. --any-plan pairs a reader's judgments by the bytes of the image alone,
whatever the plan and the round. A judgment without a partner is NO EVIDENCE:
the last lines count them, and the exit status is 1 when nothing was compared.
"""
import collections, glob, hashlib, json, os, subprocess, sys

args = [a for a in sys.argv[1:] if a != "--any-plan"]
any_plan = len(args) != len(sys.argv) - 1
place = args[4] if len(args) > 4 else "Hashing.h:366"


def dump(slip, path):
    out = subprocess.run([slip, "dump", path], stdout=subprocess.PIPE, check=True).stdout
    return json.loads(out)["sections"]


def rounds(store):
    out = collections.defaultdict(dict)
    for path in glob.glob(f"{store}/shards/*/verify.*/*.shard"):
        parts = path.split("/")
        out[parts[-3], parts[-2]][parts[-1]] = path
    return out


def rows(shard):
    out = collections.Counter()
    for f in (shard.get("verdict") or {}).get("findings") or []:
        where = f.get("where") or {}
        at = where.get("post") or where.get("pre") or {}
        name = os.path.basename(at.get("file") or "") + ":" + str(at.get("line") or 0)
        side = "".join(s for s, k in (("<", "pre"), (">", "post")) if f.get(k))
        out[name, f["name"], f["kind"] + side] += 1
    return out


texts = {}


def text(slip, store, shard):
    """The bytes of every file of the image. Its id also covers the edits."""
    key = store, shard["binding"]["overlay"]
    if key not in texts:
        files = dump(slip, f"{store}/overlays/{key[1]}.ovly")["overlay"]["files"]
        texts[key] = {f["path"]: f["post"]["content"] for f in files}
    return texts[key]


def main_file(shard):
    files = [i["path"] for i in shard["inputs"]]
    return next((os.path.basename(p) for p in files if p.endswith((".cpp", ".cc", ".cxx"))), "?")


def by_image(slip, store):
    """Every judgment by (its image, its first round) and reader, for --any-plan."""
    out, names = collections.defaultdict(dict), {}
    for (_, verify), readers in sorted(rounds(store).items(), key=lambda r: r[0][1]):
        for reader, path in readers.items():
            files = json.dumps(text(slip, store, dump(slip, path)), sort_keys=True)
            image = hashlib.sha256(files.encode()).hexdigest()
            out[image, names.setdefault(image, verify)].setdefault(reader, path)
    return out


slip_a, store_a, slip_b, store_b = args[:4]
a, b = (by_image(slip_a, store_a), by_image(slip_b, store_b)) if any_plan else (rounds(store_a), rounds(store_b))
if any_plan:
    first = {image: verify for image, verify in b}
    first.update({image: verify for image, verify in a})
    a, b = ({(image, first[image]): r for (image, _), r in x.items()} for x in (a, b))
compared = 0
for key in sorted(set(a) & set(b), key=lambda k: k[1]):
    if set(a[key]) != set(b[key]):
        print(key[1], "readers of one run only:", len(set(a[key]) ^ set(b[key])))
    count = collections.Counter()
    for reader in sorted(set(a[key]) & set(b[key])):
        x, y = dump(slip_a, a[key][reader]), dump(slip_b, b[key][reader])
        if text(slip_a, store_a, x) != text(slip_b, store_b, y):
            count["another image, not compared"] += 1
            continue
        was, now = rows(x), rows(y)
        at = [sum(n for (p, *_), n in r.items() if p == place) for r in (was, now)]
        other = {k: (was[k], now[k]) for k in set(was) | set(now) if was[k] != now[k] and k[0] != place}
        compared += 1
        states = [s["outcome"]["status"] for s in (x, y)]
        left = sum(n for (_, _, kind), n in now.items() if not kind.startswith("derived_indeterminate"))
        same = not other and states[0] == states[1]
        word = "OTHER ROWS DIFFER" if not same else "only that place" if at[0] != at[1] else "equal"
        count[word] += 1
        if word == "equal":
            continue
        print(key[1], main_file(y), states, f"{place} {at[0]} -> {at[1]},", word + ";", left, "decided rows left")
        for (p, name, kind), (n, m) in sorted(other.items()):
            print(f"    {p} {kind} {n} -> {m} {name[:90]}")
    print(key[1], dict(count))
for key in sorted(set(a) ^ set(b), key=lambda k: k[1]):
    print(key[1], "in one run only, or for another plan: SKIPPED, no evidence")
if not compared:
    print("NOTHING WAS COMPARED: this says nothing about the rows", "" if any_plan else "(try --any-plan)")
    sys.exit(1)
print("judgments compared:", compared)
