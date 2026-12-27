#!/usr/bin/env bash
# proof.sh PATCH : apply PATCH (the scrubbed one, paths relative to the root) to the copy that proof-prepare.sh made, compile the
# 104 units again and link, without the generator tools; run BasicTests
set -uo pipefail
source "$RECIPE_DIR/env.sh" >/dev/null; S=$RECIPE_WORK/standin; TREE=root; P=$S/proof; L=$S/logs/proof; mkdir -p "$L"; PATCH=$(realpath "$1")
[ -s "$PATCH" ] || { echo "NO PATCH: $1"; exit 1; }
B=$P/build/tools/clang/unittests/Basic/BasicTests
( cd "$P" && patch -s -N -f -p0 < "$PATCH" > "$L/apply.txt" 2>&1 ); RC=$?; echo "patch rc $RC files $(grep -c '^+++ ' "$PATCH")"; [ $RC = 0 ] || { cat "$L/apply.txt"; exit 1; }
rm -f "$B"; touch "$L/stamp"; cd "$P/build"
python3 -I - "$P" "$S/$TREE" "$S/work/compile_commands.json" <<'R'
import json, os, sys
p, r, db = sys.argv[1:]; n = 0
for e in json.load(open(db)):
    d = e['directory'].replace(r, p); src = os.path.normpath(os.path.join(e['directory'], e['file'])).replace(r, p)
    rel = os.path.relpath(src, d.replace(os.path.join('build', 'tools', 'clang'), os.path.join('src', 'clang'))) + '.o'
    c = [os.path.join(d, 'CMakeFiles', x, rel) for x in os.listdir(d + '/CMakeFiles') if x.endswith('.dir')]
    c = [x for x in c if os.path.isfile(x)]
    assert len(c) <= 1 and all(x.startswith(os.path.join(p, 'build') + os.sep) for x in c), (e['file'], c)
    for x in c: os.remove(x); n += 1
print('objects removed', n)
R
for t in tools/clang/lib/Support:obj.clangSupport tools/clang/lib/Support:clangSupport tools/clang/lib/Basic:obj.clangBasic tools/clang/lib/Basic:clangBasic tools/clang/lib/Lex:obj.clangLex tools/clang/lib/Lex:clangLex tools/clang/unittests/Basic:BasicTests; do
  ( cd "${t%%:*}" && tm_build make "${t##*:}/fast" ) > "$L/${t##*:}.log" 2>&1; echo "${t##*:} rc $? compiled $(grep -c 'Building CXX' "$L/${t##*:}.log") errors $(grep -c 'error:' "$L/${t##*:}.log")"
done
( cd "$P" && patch --dry-run -R -s -f -p0 < "$PATCH" > "$L/reverse.txt" 2>&1; echo "still patched rc $?" )
python3 -I - "$P" "$S/$TREE" "$S/work/compile_commands.json" "$L/stamp" <<'P'
import json, os, sys
p, r, db, st = sys.argv[1:]; t = os.path.getmtime(st); new = kept = 0; miss = []
objs = {}
for d, _, fs in os.walk(os.path.join(p, 'build', 'tools', 'clang')):
    for f in fs:
        if f.endswith('.cpp.o'): objs.setdefault(f[:-2], []).append(os.path.join(d, f))
for e in json.load(open(db)):
    src = os.path.normpath(os.path.join(e['directory'], e['file'])); base = os.path.basename(src)
    d = e['directory'].replace(r, p)
    c = [o for o in objs.get(base, []) if o.startswith(d + '/')]
    if len(c) != 1: miss.append((src[len(r):], len(c))); continue
    if os.path.getmtime(c[0]) > t: new += 1
    else: kept += 1
print('units: rebuilt', new, 'not rebuilt', kept, 'object not found', miss[:5])
P
[ -x "$B" ] || { echo "NO BINARY"; grep -h 'error:' "$L"/*.log | head; exit 1; }
echo "listed $("$B" --gtest_list_tests | grep -c '^  ')"
"$B" > "$L/basictests.log" 2>&1; echo "BasicTests rc $?"; tail -7 "$L/basictests.log"
echo "symbols in clang: before $(nm "$S/$TREE/build/tools/clang/unittests/Basic/BasicTests" | grep -c '_ZNK\?5clang'), after $(nm "$B" | grep -c '_ZNK\?5clang')"
