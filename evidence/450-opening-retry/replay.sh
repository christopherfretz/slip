#!/usr/bin/env bash
set -euo pipefail
: "${SLIP:?provide absolute path of slip binary}"
export SLIP_HARNESS=1 KILN_RESOURCE_DIR=${KILN_RESOURCE_DIR:-/usr/lib/llvm-19/lib/clang/19}
here=$(cd "$(dirname "$0")" && pwd)
mkdir "$1"; cd "$1"; cp -R "$here/src" .; cp "$here/policy" .
python3 - <<'PY'
from pathlib import Path
import json
src=Path.cwd()/'src'
main=str(src/'m.cpp')
(src/'compile_commands.json').write_text(json.dumps([dict(directory=str(src),file=main,arguments=['/usr/bin/clang++-19','-std=c++20','-I'+str(src),'-c',main])]))
PY
"$SLIP" --version
clang++-19 -std=c++20 "$PWD/src/m.cpp" -o pre
./pre
own=("--owned" "$PWD/src" "--readonly" "$PWD/src/dep")
"$SLIP" migrate run --from legacy --to acme -j 1 --judge-rounds 0 --policy "$PWD/policy" --db "$PWD/src/compile_commands.json" "${own[@]}" --store "$PWD/store" --summary "$PWD/summary.json" --relative-to "$PWD/src" --patch "$PWD/final.patch" --vfs "$PWD/vfs.json" --declared "$PWD/declared.decl"
python3 - <<'PY'
import json
s=json.load(open('summary.json'));print(s['stop_reason'],[(x['pins_added'],x['lookup_retries']) for x in s['rounds']])
PY
cat final.patch
clang++-19 -std=c++20 -ivfsoverlay "$PWD/vfs.json" "$PWD/src/m.cpp" -o post
./post
read -r plan overlay < <(python3 -c 'import json;s=json.load(open("summary.json"));print(s["plan"],s["overlay"])')
"$SLIP" parse --store "$PWD/store" --plan "$plan" "${own[@]}" -j 1
"$SLIP" verify --store "$PWD/store" --plan "$plan" --declared "$PWD/declared.decl" --overlay "$overlay" --round 1 --report "$PWD/verify.json" -j 1
