#!/usr/bin/env bash
# SLIP=/absolute/path/to/slip CXX=clang++ ./probes/187-class-a/replay.sh
set -euo pipefail
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
work=$(mktemp -d)
export TMPDIR="$work"
attr=c32f94f8e3831c414b4db690cdbaf00d90cab378
root=probes/185-c1-attribution
r2=r2-dependent-operator-global-template
r3=r3-dependent-operator-header-after-directive
git -C "$repo" archive "$attr" "$root/run.sh" "$root/$r2" "$root/$r3" | tar -x -C "$work"
cd "$work/$root"

run() {
    local label=$1 repro=$2 output scratch
    output=$(./run.sh "$repro")
    scratch=${output##*scratch: }
    printf '%s %s\n%s\n' "$label" "$repro" "$output"
    python3 - "$scratch" <<'PY'
import json
import pathlib
import sys

p = pathlib.Path(sys.argv[1])
if not (p / 'summary.json').is_file():
    raise SystemExit((p / 'out.txt').read_text())
summary = json.loads((p / 'summary.json').read_text())
print('rounds:', [(r['round'], r['movers'], r['stayers'], r['stop_reason']) for r in summary['rounds']])
for audit in sorted((p / 'store').glob('class-a.*')):
    for line in audit.read_text().splitlines():
        print(audit.name, line)
PY
    if [[ -f "$scratch/final.patch" ]]; then
        cat "$scratch/final.patch"
    fi
    if [[ -s "$scratch/final.patch" ]]; then
        if "${CXX:-clang++}" --no-default-config -std=c++20 -fsyntax-only \
            -I"$scratch/src" -ivfsoverlay "$scratch/vfs.json" "$scratch/src/"*.cpp; then
            echo "clang accepted"
        else
            echo "clang rejected"
        fi
    fi
}

for repro in "$r2" "$r3"; do
    run original "$repro"
    cp -r "$repro" "$repro-paired"
    case "$repro" in
        "$r2") declaration=num.h ;;
        "$r3") declaration=str.h ;;
    esac
    printf '\nnamespace legacy { struct Anchor {}; }\n' >> "$repro-paired/src/$declaration"
    printf 'stay legacy::Anchor\n' > "$repro-paired/policy.txt"
    run anchored "$repro-paired"
done

cp -r "$r2-paired" "$r2-block"
sed -i '/^using namespace legacy;$/d; s/{ return N/{ using namespace legacy; return N/' \
    "$r2-block/src/a.cpp"
run block-directive "$r2-block"

cp -r "$r3-paired" "$r3-other-order"
other="$r3-other-order/src"
printf '#pragma once\nusing namespace legacy;\n' > "$other/route.h"
cp "$other/route.h" "$other/dep/fixed.h"
sed -i 's/^using namespace legacy;$/#include "route.h"/' "$other/a.cpp"
cat > "$other/b.cpp" <<'CPP'
#include "str.h"
#include "dep/fixed.h"
#include "dep/lock.h"
#include "route.h"
CPP
run other-observer-order "$r3-other-order"
