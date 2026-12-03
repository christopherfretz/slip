#!/bin/bash
# Review 256 r1, residue (7): which build-script run the gate's maps keep, and
# what cargo's messages offer to link a unit to its run. $1 = the R7 dir made
# by zz_review-256r1-probes.sh (its repo/), $2 = xtask binary.
set -u
d=$1; XT=$2; C=${CARGO:-cargo}
host=$(rustc -vV | sed -n 's/^host: //p'); RVAR=CARGO_TARGET_$(echo "$host" | tr 'a-z.-' 'A-Z__')_RUNNER
cd "$d/repo"
order() { python3 -I -c '
import json,sys
for l in open(sys.argv[1]):
    try: v=json.loads(l)
    except Exception: continue
    if v.get("reason")=="build-script-executed" and "/p#" in v["package_id"]:
        print("  bse", v["out_dir"].split("/build/")[1], v["env"])
    if v.get("reason")=="compiler-artifact" and "/p#" in v["package_id"]:
        print("  art", v["target"]["kind"], v["target"]["name"], "test" if v["profile"]["test"] else "-", "features=%s" % v["features"], [f.split("/debug/")[1] for f in v["filenames"]], "fresh=%s" % v["fresh"])
' "$1"; }
for i in 1 2 3 4; do
  rm -rf "$d/t$i"
  env -u "$RVAR" -u MAKEFLAGS CARGO_HOME="$d/home" CARGO_TARGET_DIR="$d/t$i" "$C" test --no-run --message-format=json-render-diagnostics -j $i > "$d/s$i.jsonl" 2>/dev/null
  echo "clean build -j $i:"; order "$d/s$i.jsonl"
  env -u "$RVAR" -u MAKEFLAGS -u SLIP_CI_REQUIRE_NO_SKIPS CARGO="$C" CARGO_HOME="$d/home" CARGO_TARGET_DIR="$d/t$i" SLIP_TEST_ROOT="$d" "$C" xtask ci --step test > "$d/ci$i.txt" 2>&1
  echo "  gate on the same target: $(grep -E '^ci: (ok|FAILED)' "$d/ci$i.txt") $(grep -E '^test (out_dir|pfeat)' "$d/ci$i.txt" | tr '\n' ' ')"
done
echo "unit graph (nightly gate via RUSTC_BOOTSTRAP):"
env -u "$RVAR" -u MAKEFLAGS RUSTC_BOOTSTRAP=1 CARGO_HOME="$d/home" CARGO_TARGET_DIR="$d/t1" "$C" test --no-run -Z unstable-options --unit-graph > "$d/ug.json" 2> "$d/ug.err"; echo "  exit $? $(head -c 200 "$d/ug.err")"
python3 -I -c '
import json,sys
g=json.load(open(sys.argv[1]))
for i,u in enumerate(g["units"]):
    if "/p#" in u["pkg_id"]:
        print("  unit",i,u["mode"],u["target"]["name"],"features=%s"%u["features"],"deps=%s"%[x["index"] for x in u["dependencies"]])
' "$d/ug.json" 2>&1 | head -20
