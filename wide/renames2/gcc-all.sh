#!/usr/bin/env bash
# gcc-all.sh ROOT OUT [OPTION...]      g++ -fsyntax-only over every unit of the stand-in, by make, so that it shares the job slots. Not the bar
# (that is parse-units.sh): a quick look at all errors at once. Prints each unit with errors.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"; OUT="$(realpath -m "$2")"; shift 2
declare -F tm_build >/dev/null || { echo "gcc-all.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "gcc-all.sh: $OUT exists" >&2; exit 2; }
mkdir -p "$OUT"
python3 -I - "$ROOT" "$OUT" "$@" <<'PY'
import json, shlex, sys
root, out, *extra = sys.argv[1:]
units = list({e['file']: e for e in json.load(open(root + '/wide/clang.json'))}.values())
with open(out + '/Makefile', 'w') as m:
    m.write('all: %s\n' % ' '.join('u%d' % i for i in range(len(units))))
    for i, e in enumerate(units):
        a, skip = [], False
        for x in e['arguments']:
            if skip or x == '-o':
                skip = not skip
            elif x != '-c' and not x.startswith('--gcc-install-dir'):
                a.append(x)
        cmd = shlex.join(a + ['-fsyntax-only', '-w', '-O0', '-fmax-errors=40'] + extra).replace('$', '$$')
        m.write('u%d:\n\t@cd %s && %s 2> %s/%d.err || echo %s >> %s/bad.txt\n' % (
            i, shlex.quote(e['directory']), cmd, out, i, shlex.quote('%d %s' % (i, e['file'].replace(root + '/', ''))), out))
print('%d units' % len(units))
PY
touch "$OUT/bad.txt"
tm_build make -s -C "$OUT" all
echo "units with errors: $(wc -l < "$OUT/bad.txt")"
