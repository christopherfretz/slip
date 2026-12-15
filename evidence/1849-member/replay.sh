#!/usr/bin/env bash
set -euo pipefail
: "${SLIP:?set SLIP to the absolute path of the built binary}"
src=$(cd "$(dirname "$0")" && pwd)
mkdir "$1"
cd "$1"
cp "$src/t.cc" .
export SLIP_HARNESS=1
export PATH=/usr/lib/llvm-19/bin:$PATH
export KILN_RESOURCE_DIR=${KILN_RESOURCE_DIR:-/usr/lib/llvm-19/lib/clang/19}
python3 - <<'PY'
import json
from pathlib import Path
f = str(Path.cwd() / 't.cc')
Path('compile_commands.json').write_text(json.dumps([dict(
    directory=str(Path.cwd()), file=f, arguments=['clang++-19','-std=c++20','-c',f])]))
PY
clang++-19 -std=c++20 "$PWD/t.cc" -o pre
./pre
"$SLIP" migrate run --from legacy --to acme --owned "$PWD" --db "$PWD/compile_commands.json" \
  --store "$PWD/store" --summary "$PWD/summary.json" --declared "$PWD/declared.decl" \
  --vfs "$PWD/vfs.json" --patch "$PWD/patch" --closed-world --policy "$src/policy" -j 1
read -r plan overlay rounds < <(python3 -c 'import json;s=json.load(open("summary.json"));print(s["plan"],s["overlay"],s["rounds_run"])')
cut -f1-3 "store/stay-explain.$rounds"
cat patch
clang++-19 -std=c++20 -ivfsoverlay "$PWD/vfs.json" "$PWD/t.cc" -o post
./post
"$SLIP" parse --store "$PWD/store" --plan "$plan" --owned "$PWD" -j 1
"$SLIP" verify --store "$PWD/store" --plan "$plan" --declared "$PWD/declared.decl" \
  --round 1 --overlay "$overlay" -j 1 --report "$PWD/verify.json"
python3 - <<'PY'
import json
s = json.load(open('summary.json'))['stayer_census']
v = json.load(open('verify.json'))['verdict']
print(s['movers'], 'movers', s['stayers'], 'stayers', v)
assert v == 'verified'
PY
