#!/usr/bin/env bash
# build.sh ROOT OUT WORK: the build of the moved tree, in the stand-in's own build folder (its makefiles hold whole paths).
#
#   ROOT   the stand-in, a git repository; OUT/final.patch is applied to it (after `git apply --check` on a fresh copy, WORK/copy)
#   WORK   a new directory: the logs and the tables
#
# The generator `clang-tblgen` is not in the run's database (wide_db.py leaves the TableGen tools out), and it reads
# clang/Support/RISCVVIntrinsicUtils.h, which moves. So: (1) its one reader is compiled as it is, to see the error; (2) one line of
# it is edited by hand, and the generator is built; (3) the generated files are kept as the patch leaves them, newer than the
# generator, since it would write them again with the old namespace in its texts. Then the objects, the links, the tests.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")" OUT="$(realpath "$2")" W="$(realpath -m "$3")"
declare -F tm_build >/dev/null || { echo "source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$W" ] || { echo "$W exists" >&2; exit 2; }
mkdir -p "$W"; P="$OUT/final.patch"; B="$ROOT/build"; E=src/clang/utils/TableGen/RISCVVEmitter.cpp
say() { echo "$(date -u +%H:%M:%S) $*" | tee -a "$W/steps.txt"; }

git -C "$ROOT" worktree add -q --detach "$W/copy" HEAD
git -C "$W/copy" apply --check "$P"; say "git apply --check on a copy: exit $?"
git -C "$ROOT" apply --numstat "$P" > "$W/numstat"
say "files $(wc -l < "$W/numstat"), generated ones $(grep -c "	build/" "$W/numstat"), lines $(awk '{a+=$1; d+=$2} END {print "+" a " -" d}' "$W/numstat")"
# The patched files keep their times: nothing that was built for the generators looks older than its source.
cut -f3 "$W/numstat" > "$W/files"
( cd "$ROOT" && while read -r f; do stat -c "%Y %n" "$f"; done < "$W/files" ) > "$W/times"
git -C "$ROOT" apply "$P"; rc=$?; say "git apply: exit $rc"; [ "$rc" = 0 ] || exit 1
( cd "$ROOT" && while read -r t f; do touch -d "@$t" "$f"; done < "$W/times" )
git -C "$ROOT" add -A && git -C "$ROOT" commit -qm "The move" && say "committed"

python3 -I - "$B/compile_commands.json" "$E" > "$W/emitter.sh" <<'P'
import json, sys
e = next(e for e in json.load(open(sys.argv[1])) if e['file'].endswith(sys.argv[2]))
print('cd %s && %s -fsyntax-only' % (e['directory'], e['command'].split(' -o ')[0] + ' ' + e['file']))
P
bash "$W/emitter.sh" > "$W/emitter.log" 2>&1; say "the generator's source that reads a moved header, as it is: exit $?; $(grep -m1 -oE 'error: .*' "$W/emitter.log")"
sed -i 's/^using namespace clang::RISCV;/using namespace llvm::RISCV;/' "$ROOT/$E"
git -C "$ROOT" diff --stat | tail -1
touch "$ROOT"/src/clang/include/clang/Support/RISCVVIntrinsicUtils.h "$ROOT"/src/clang/lib/Support/RISCVVIntrinsicUtils.cpp
tm_build make -C "$B" --output-sync=target clang-tblgen > "$W/tblgen.log" 2>&1; say "clang-tblgen with that line edited: exit $?"
git -C "$ROOT" ls-files build | sed "s|^|$ROOT/|" | xargs -d '\n' touch
say "generated files that differ from the patch: $(git -C "$ROOT" diff --name-only -- build | wc -l)"

date +%s > "$W/began"
tm_build make -C "$B" -k --output-sync=target tools/clang/all > "$W/all.log" 2>&1; say "make -k tools/clang/all: exit $?"
say "generated files that differ from the patch: $(git -C "$ROOT" diff --name-only -- build | wc -l)"
python3 -I "$here/built.py" "$B" "$W/all.log" "$W/began" > "$W/objects.md" 2>&1; head -5 "$W/objects.md"
tm_build make -C "$B" -k --output-sync=target clang > "$W/clang.log" 2>&1; say "make clang: exit $?"
[ -x "$B/bin/clang" ] && [ "$B/bin/clang" -nt "$W/began" ] && say "bin/clang: linked" || say "bin/clang: not linked"
if [ -x "$B/bin/clang" ]; then
  mkdir -p "$W/hello"; cd "$W/hello"
  printf '#include <stdio.h>\nint main(void) { puts("hello from C"); return 0; }\n' > c.c
  printf '#include <iostream>\n#include <vector>\nint main() { std::vector<int> v{1, 2, 3}; int s = 0; for (int x : v) s += x; std::cout << "hello from C++ " << s << "\\n"; }\n' > x.cpp
  "$B/bin/clang" --version > version.txt 2>&1; say "clang --version: exit $?; $(head -1 version.txt)"
  "$B/bin/clang" c.c -o c > c.log 2>&1 && ./c > c.out 2>&1; say "hello in C: exit $?; $(cat c.out 2>/dev/null)"
  "$B/bin/clang++" -O2 x.cpp -o x > x.log 2>&1 && ./x > x.out 2>&1; say "hello in C++: exit $?; $(cat x.out 2>/dev/null)"
fi
