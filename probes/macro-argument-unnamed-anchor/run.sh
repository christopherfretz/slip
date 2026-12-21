#!/bin/bash
# Usage: SLIP=path/to/slip ./run.sh macro|control
# Migrates llvm -> mason with site ladders in one case directory (closed world, the case directory owned) and then
# verifies the image as the corpus harness does (fresh parse store, the overlay copied in).
set -u
here=$(cd "$(dirname "$0")" && pwd); d="$here/$1"; S=${SLIP:?set SLIP}; cd "$d"
rm -rf st vs final.patch summary.json declared.decl vfs.json report.json compile_commands.json
printf '[{"directory":"%s","file":"%s/a.cpp","arguments":["clang++","-std=c++17","-c","a.cpp","-o","a.o"]}]\n' "$d" "$d" > compile_commands.json
SLIP_HARNESS=1 "$S" migrate run --db compile_commands.json --from llvm --to mason --store st --max-rounds 6 \
  --patch final.patch --summary summary.json --declared declared.decl --vfs vfs.json --closed-world \
  --placement-assumptions --owned "$d" --site-ladders --judge-rounds 4 > migrate.txt 2>&1
tail -2 migrate.txt
ov=$(python3 -c "import json;print(json.load(open('summary.json')).get('overlay'))")
if [ "$ov" = None ]; then
  python3 -c "import json;print('frozen:', [u['refusal_reasons'] for u in json.load(open('summary.json'))['units']])"
  for f in st/shards/*/verify.*/*.shard; do
    "$S" dump "$f" | python3 -c "
import json,sys
d=json.load(sys.stdin)['sections']
print('judge pass:', d['outcome']['status'], d['outcome']['message'][:160])"
  done
  exit 0
fi
SLIP_HARNESS=1 "$S" parse --db compile_commands.json --store vs --owned "$d" > parse.txt 2>&1
plan=$(grep -o '[0-9a-f]\{64\}' parse.txt | head -1)
mkdir -p vs/overlays vs/blobs; cp st/overlays/"$ov".ovly vs/overlays/; cp -n st/blobs/* vs/blobs/ 2>/dev/null
SLIP_HARNESS=1 "$S" verify --plan "$plan" --store vs --declared declared.decl --overlay "$ov" --findings 100 \
  --locate 16 --report report.json --round 1 > verify.txt 2>&1
grep -E "^(verdict|findings)" verify.txt; grep "^[-+] " final.patch
