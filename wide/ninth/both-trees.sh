#!/usr/bin/env bash
# both-trees.sh ROOT TWIN WORK LOG...: the objects of clang that failed in LOG (make -k): does the same object fail in the unmoved
# tree too (TWIN, twin.sh)? Those that do are compiled in ROOT with -std=c++20, as llvm-libs.sh does for LLVM's own, so that what
# needs them can be linked; the others are failures of the move and stay so. WORK/both.tsv: object, error moved, error unmoved.
set -uo pipefail
declare -F tm_build >/dev/null || { echo "source the recipe env.sh first" >&2; exit 2; }
ROOT="$(realpath "$1")" TWIN="$(realpath "$2")" W="$(realpath -m "$3")"; shift 3; mkdir -p "$W"
grep -hoE '^make\S*: \*\*\* \[.*: \S+\.o\] ' "$@" | sed 's/.*: //; s/\] $//' | sort -u > "$W/failed"
k="$(tm_slots 2048)"
tm_fixed "$k" sh -c 'exec python3 -I - "$@" "${TM_JOBS_SLOTS:-1}"' _ "$ROOT" "$TWIN" "$W" <<'P'
import concurrent.futures, json, re, subprocess, sys
root, twin, w, n = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
want = set(open(w + '/failed').read().split())
cmds = {e['output']: e for e in json.load(open('%s/build/compile_commands.json' % root)) if e['output'] in want}


def run(o, tree, std):
    e = cmds[o]
    c = e['command'].replace(root, tree)
    obj = '%s/build/%s' % (tree, o)
    c = c.replace('-std=c++23', std) + ' -MD -MT %s -MF %s.d' % (o, obj)
    p = subprocess.run(c, shell=True, cwd=e['directory'].replace(root, tree), capture_output=True, text=True, errors='replace')
    m = re.search(r'^(\S+?):(\d+):\d+: (?:fatal )?error: (.*)', p.stderr, re.M)
    return p.returncode, ('%s:%s: %s' % (m[1].replace(tree + '/', ''), m[2], m[3][:300])) if m else p.stderr[-200:].replace('\n', ' ')


def one(o):
    before = run(o, twin, '-std=c++23')
    after = run(o, root, '-std=c++23')
    return o, after, before, run(o, root, '-std=c++20') if after[0] and before[0] else None


with concurrent.futures.ThreadPoolExecutor(n) as pool:
    got = list(pool.map(one, sorted(cmds)))
with open(w + '/both.tsv', 'w') as f:
    for o, a, b, c in got:
        f.write('%s\t%s\t%s\t%s\n' % (o, a[1] if a[0] else 'ok', b[1] if b[0] else 'ok', '-' if c is None else 'ok' if not c[0] else c[1]))
print('failed objects %d; fail in both trees %d, of these built with -std=c++20 %d; fail only after the move %d; fail no more %d' % (
    len(got), sum(bool(a[0] and b[0]) for _, a, b, _ in got), sum(c is not None and not c[0] for *_, c in got),
    sum(bool(a[0] and not b[0]) for _, a, b, _ in got), sum(not a[0] for _, a, *_ in got)))
P
