#!/usr/bin/env bash
# remedy.sh TWIN RUN OUT SLIP UNITS [HEADER]: a small run on the unmoved copy TWIN with RUN's database entries whose source ends in one of
# UNITS (a,b). With HEADER, one unit is added: a file that only includes HEADER, with the flags of LLVM's lib/CodeGen.
# Does the run then report the clash with LLVM's own name? Slip writes a patch into OUT; TWIN gets only wide/see.cpp.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
T="$(realpath "$1")" R="$(realpath "$2")" O="$(realpath -m "$3")" S="$(realpath "$4")" UNITS="$5" HEADER="${6:-}"
[ ! -e "$O" ] || { echo "$O exists" >&2; exit 2; }
mkdir -p "$O" "$T/wide"
python3 -I - "$T" "$R" "$O" "$UNITS" "$HEADER" <<'P'
import json, os, shlex, sys
t, r, o, units, header = sys.argv[1:]
text = open(r + '/section.json').read(); root = json.loads(open(r + '/section.json').read())[0]['file'].split('/src/')[0]
db = [e for e in json.loads(text.replace(root + '/', t + '/')) if e['file'].endswith(tuple(units.split(',')))]
if header:
    open(t + '/wide/see.cpp', 'w').write(f'#include "{header}"\n')
    e = next(e for e in json.load(open(os.path.join(t, 'build', 'compile_commands.json'))) if e['file'].endswith('/src/llvm/lib/CodeGen/LiveVariables.cpp'))
    a = [x for x in shlex.split(e['command']) if x != '-fno-lifetime-dse']
    a = ['-std=gnu++23' if x.startswith('-std=') else x for x in a]
    a.insert(1, '--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13')
    a[a.index('-o') + 1] = 'see.cpp.o'; a[-1] = t + '/wide/see.cpp'
    db.append({'directory': e['directory'], 'arguments': a, 'file': a[-1], 'output': 'lib/CodeGen/see.cpp.o'})
json.dump(db, open(o + '/section.json', 'w'), indent=0)
open(o + '/owned.txt', 'w').write(open(r + '/owned.txt').read().replace(root + '/', t + '/'))
print(len(db), 'units')
P
ownership=()
while read -r d; do ownership+=(--owned "$d"); [ ! -d "$d" ] || ownership+=(--unobserved "$d"); done < "$O/owned.txt"
export SLIP_HARNESS=1; cd "$O"; # A step for a name that these units do not read stops the run, so STEPS can name a shorter file.
cp "${STEPS:-$here/../fifth/steps}" steps
rc=0
tm_build /usr/bin/time -v -o migrate.time "$S" migrate run --db section.json --from clang --to llvm --placement-assumptions --judged-control --judge-rounds 1 \
  --outcome-digest only --relative-to "$T" "${ownership[@]}" --unlisted-readonly --steps "$O/steps" --store "$O/store" --patch "$O/final.patch" \
  --vfs "$O/vfs.json" --declared "$O/declared" --rounds-dir "$O/rounds" --summary "$O/summary.json" --memory 16G > migrate.log 2>&1 || rc=$?
echo "exit $rc"
