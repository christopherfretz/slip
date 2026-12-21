#!/bin/bash
# Usage: SLIP=path/to/slip ./run.sh case|control
# Migrates llvm -> mason with site ladders (4 judge rounds) in one directory: <dir>/src is owned (closed world),
# <dir>/gen is generated (--rebuilt), <dir>/ro (control only) is read-only. Then verifies the final image as the
# corpus harness does (fresh parse store, the overlay copied in), and prints each judge pass from the round records.
set -u
here=$(cd "$(dirname "$0")" && pwd); d="$here/$1"; S=${SLIP:?set SLIP}; cd "$d"
rm -rf rounds st vs final.patch summary.json declared.decl vfs.json report.json compile_commands.json
inc=(); roots=(); for x in gen ro; do [ -d "$x" ] && inc+=("\"-I\",\"$d/$x\","); done
[ -d gen ] && roots+=(--rebuilt "$d/gen"); [ -d ro ] && roots+=(--readonly "$d/ro")
{ printf '['; sep=; for f in src/*.cpp; do
  printf '%s{"directory":"%s/src","file":"%s/%s","arguments":["clang++","-std=c++17",%s"-c","%s","-o","%s.o"]}' \
    "$sep" "$d" "$d" "$f" "$(IFS=; echo "${inc[*]}")" "$d/$f" "$d/$f"; sep=,; done; printf ']\n'; } > compile_commands.json
mkdir -p rounds
SLIP_HARNESS=1 "$S" migrate run --db compile_commands.json --from llvm --to mason --store st --max-rounds 6 \
  --patch final.patch --summary summary.json --declared declared.decl --vfs vfs.json --closed-world \
  --placement-assumptions --owned "$d/src" "${roots[@]}" --site-ladders --judge-rounds 4 --rounds-dir "$d/rounds" \
  > migrate.txt 2>&1
tail -1 migrate.txt | cut -c1-200
SLIP="$S" python3 - <<'PY'
import json, glob, os, subprocess
S = os.environ["SLIP"]; b = os.path.basename
last = sorted(glob.glob("rounds/site-ladders-*.json"))[-1]
sl = json.load(open(last))["site_ladders"]
for i, bl in enumerate(sl["blame"]):
    ov = json.loads(subprocess.run([S, "dump", "st/overlays/%s.ovly" % bl["overlay"]],
                                   capture_output=True, text=True).stdout)["sections"]["overlay"]
    print("pass %d: trial elements %s" % (i + 1, [t["element"] for t in bl["trial_elements"]]))
    for f in ov["files"]:
        post = open("st/blobs/" + f["post"]["content"]).read()
        for line in post.split("\n"):
            if "namespace" in line and not line.lstrip().startswith("}"):
                print("  image %-6s %s" % (b(f["path"]), line.strip()))
            elif "namespace llvm {" in line:
                print("  image %-6s %s" % (b(f["path"]), line.strip()))
    for r in bl["refutations"]:
        t, ev = r.get("target") or {}, r.get("evidence") or {}
        msg = ev.get("message") or "%s %s" % (ev.get("kind"), (ev.get("post") or {}).get("what", "").split(" (")[0])
        print("  refuted %s %s..%s (%s, %s): %s" % (b(t.get("path", "")), t.get("lo"), t.get("hi"), r["reason"], r["blame"], msg))
for e in sl["elements"]:
    o = e.get("origin") or {}
    print("element %d %s at %s %s..%s: %s" % (e["id"], e["kind"], b(o.get("path", "")), o.get("lo"), o.get("hi"), e["state"]))
print("directive_skips:", sl["directive_skips"])
PY
ov=$(python3 -c "import json;print(json.load(open('summary.json')).get('overlay'))")
SLIP_HARNESS=1 "$S" parse --db compile_commands.json --store vs --owned "$d/src" "${roots[@]}" > parse.txt 2>&1
plan=$(grep -o '[0-9a-f]\{64\}' parse.txt | head -1)
mkdir -p vs/overlays vs/blobs; cp st/overlays/"$ov".ovly vs/overlays/; cp -n st/blobs/* vs/blobs/ 2>/dev/null
SLIP_HARNESS=1 "$S" verify --plan "$plan" --store vs --declared declared.decl --overlay "$ov" --findings 100 \
  --locate 16 --report report.json --round 1 > verify.txt 2>&1
grep -E "^(verdict|findings)" verify.txt; grep -E '^[-+][^-+]' final.patch
