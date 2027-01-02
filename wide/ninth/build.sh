#!/usr/bin/env bash
# build.sh ROOT PATCH WORK [TARGET...]: the build of the moved tree, in the stand-in's own build folder (its makefiles hold whole paths).
#
#   ROOT   the stand-in, a git repository; PATCH is applied to it (after `git apply --check` on a fresh copy, WORK/copy)
#   WORK   a new directory: the logs and the tables
#   TARGET the targets in place of all of tools/clang (to try the script: a few objects); then `clang` is not built either
#
# The generator `clang-tblgen` is not in the run's database (wide_db.py leaves the TableGen tools out), and it reads
# clang/Support/RISCVVIntrinsicUtils.h, which moves. So: (1) its one reader is compiled as it is, to see the error; (2) one line of
# it is edited by hand, and the generator is built; (3) the generated files are kept as the patch leaves them, newer than the
# generator, since it would write them again with the old namespace in its texts. Then the objects and the links, `clang` first.
# Needs LLVM's own libraries built before (prebuild.sh), or builds them on the way.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")" P="$(realpath "$2")" W="$(realpath -m "$3")"; shift 3
declare -F tm_build >/dev/null || { echo "source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$W" ] || { echo "$W exists" >&2; exit 2; }
mkdir -p "$W"; B="$ROOT/build"; E=src/clang/utils/TableGen/RISCVVEmitter.cpp
say() { echo "$(date -u +%H:%M:%S) $*" | tee -a "$W/steps.txt"; }

p=-p1; grep -q '^--- a/' "$P" || p=-p0  # the run's patch has no a/ and b/ before its paths
git -C "$ROOT" worktree add -q --detach "$W/copy" HEAD
git -C "$W/copy" apply "$p" --check "$P"; say "git apply --check on a copy: exit $?"
git -C "$ROOT" apply "$p" --numstat "$P" > "$W/numstat"
say "files $(wc -l < "$W/numstat"), generated ones $(grep -c "	build/" "$W/numstat"), lines $(awk '{a+=$1; d+=$2} END {print "+" a " -" d}' "$W/numstat")"
# The patched files keep their times: nothing that was built for the generators looks older than its source.
cut -f3 "$W/numstat" > "$W/files"
( cd "$ROOT" && while read -r f; do stat -c "%Y %n" "$f"; done < "$W/files" ) > "$W/times"
git -C "$ROOT" apply "$p" "$P"; rc=$?; say "git apply: exit $rc"; [ "$rc" = 0 ] || exit 1
( cd "$ROOT" && while read -r t f; do touch -d "@$t" "$f"; done < "$W/times" )
git -C "$ROOT" add -A && git -C "$ROOT" commit -qm "The move" && say "committed"

python3 -I - "$B/compile_commands.json" "$E" > "$W/emitter.sh" <<'P'
import json, sys
e = next(e for e in json.load(open(sys.argv[1])) if e['file'].endswith(sys.argv[2]))
print('cd %s && %s -fsyntax-only %s' % (e['directory'], e['command'].split(' -o ')[0], e['file']))
P
bash "$W/emitter.sh" > "$W/emitter.log" 2>&1; say "the generator's source that reads a moved header, as it is: exit $?; $(grep -m1 -oE 'error: .*' "$W/emitter.log")"
if grep -q "error:" "$W/emitter.log"; then  # only where the move took the name away
  sed -i 's/^using namespace clang::RISCV;/using namespace llvm::RISCV;/' "$ROOT/$E"
  bash "$W/emitter.sh" > "$W/emitter-edited.log" 2>&1; say "the same with that line edited: exit $?; $(grep -m1 -oE 'error: .*' "$W/emitter-edited.log")"
  # Two more generators write the old namespace into files (not seen by the run, and not needed for this build, which keeps the files).
  T="$ROOT/src/clang/utils/TableGen"
  sed -i 's/OS << "namespace clang {/OS << "namespace llvm {/; s/"} \/\/ end namespace clang\\n"/"} \/\/ end namespace llvm\\n"/; s/"  clang::Attr \*CreatedAttr/"  llvm::Attr *CreatedAttr/' "$T/ClangAttrEmitter.cpp"
  sed -i 's/OS << "using namespace clang;/OS << "using namespace llvm;/' "$T/ClangOpenCLBuiltinEmitter.cpp"
  git -C "$ROOT" diff > "$W/after-the-move.patch"; say "edited by hand after the move:$(git -C "$ROOT" diff --shortstat)"
fi
touch "$ROOT"/src/clang/include/clang/Support/RISCVVIntrinsicUtils.h "$ROOT"/src/clang/lib/Support/RISCVVIntrinsicUtils.cpp
tm_build make -C "$B" -k --output-sync=target clang-tblgen > "$W/tblgen.log" 2>&1; say "clang-tblgen: exit $?; $(grep -m1 -oE 'error: .*' "$W/tblgen.log")"
git -C "$ROOT" ls-files build | sed "s|^|$ROOT/|" | xargs -d '\n' touch
changed() { say "generated files that differ from the patch: $(git -C "$ROOT" diff --name-only -- build | wc -l)"; }
changed
python3 -I "$here/regen.py" "$ROOT" "$W/regen" 8 > "$W/regen.md" 2>&1; say "the generators against the tree: $(head -1 "$W/regen.md")"

date +%s > "$W/began"
if [ "$#" -gt 0 ]; then
  tm_build make -C "$B" -k --output-sync=target "$@" > "$W/all.log" 2>&1; say "make -k $*: exit $?"
else
  tm_build make -C "$B" -f CMakeFiles/Makefile2 -k --output-sync=target tools/clang/all > "$W/all.log" 2>&1; say "make -k tools/clang/all: exit $?"
fi
changed
python3 -I "$here/built.py" "$B" "$W/all.log" "$W/began" > "$W/objects.md" 2>&1; head -5 "$W/objects.md"
[ -x "$B/bin/clang" ] && [ "$(stat -Lc %Y "$B/bin/clang")" -ge "$(cat "$W/began")" ] && say "bin/clang: linked" || { say "bin/clang: not linked"; exit 0; }
bash "$here/hello.sh" "$B" "$W"
