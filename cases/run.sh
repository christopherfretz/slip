#!/bin/bash
# SLIP=<slip binary> [CXX=g++] [STD=c++17] [EXTRA_INC=<dir>] run.sh CASE
#
# Runs one case with Part B's `slip migrate run` options of `onboarding/first-look.md`, migrating namespace `legacy` to `acme`. CASE/src is owned and
# unobserved; CASE/ro and everything else is read-only (--unlisted-readonly).
# Output goes to CASE/out (log, final.patch, summary.json, rounds/, store/).
# Case c3b needs Boost: EXTRA_INC=<directory that holds boost/config.hpp>.
# COMPARE_WITH=<absolute path of the real g++> turns on the compiler comparison: CXX is mapped with --compiler to a
# copy of GXX_WRAPPER (the kit's onboarding/gxx-wrapper.sh) that runs that g++ (give CXX as an absolute path too).
# A case with a file CASE/policy runs with --policy CASE/policy (for example `stay legacy::proj::imp::R`).
set -u
: "${SLIP:?set SLIP to the slip binary}"
CXX=${CXX:-g++}
STD=${STD:-c++17}
N=$1
cd "$(dirname "$0")/$N" || exit 2
P=$PWD
INC=("-I$P/ro")
[ -n "${EXTRA_INC:-}" ] && INC+=("-I$EXTRA_INC")
rm -rf out && mkdir out
args=$(printf '"%s",' "$CXX" "-std=$STD" "${INC[@]}" -c "$P/src/a.cpp" -o "$P/out/a.o")
cat > out/compile_commands.json <<J
[{"directory":"$P","file":"$P/src/a.cpp","arguments":[${args%,}]}]
J
"$CXX" "-std=$STD" "${INC[@]}" -fsyntax-only src/a.cpp || { echo "$N: compiler rejects the case"; exit 1; }
POL=()
[ -f "$P/policy" ] && POL=(--policy "$P/policy")
CMP=()
if [ -n "${COMPARE_WITH:-}" ]; then
  cp "${GXX_WRAPPER:?set GXX_WRAPPER to onboarding/gxx-wrapper.sh}" out/gxx-1 && chmod +x out/gxx-1
  printf '%s\n' "$COMPARE_WITH" > out/gxx-1.compiler
  CMP=(--compiler "$CXX=$P/out/gxx-1")
fi
SLIP_HARNESS=1 SLIP_TRIAL_REACH_HOLDS=1 "$SLIP" migrate run "${CMP[@]}" "${POL[@]}" --db out/compile_commands.json --from legacy --to acme \
  --closed-world --placement-assumptions --judged-control --judge-rounds 2 --max-rounds 12 \
  --relative-to "$P" --owned "$P/src" --unobserved "$P/src" --unlisted-readonly \
  --store out/store --patch out/final.patch --vfs out/vfs.json --declared out/declared \
  --rounds-dir out/rounds --summary out/summary.json -j 2 > out/log 2>&1
echo "$N: exit $?, final.patch $(wc -l < out/final.patch) lines"
head -1 out/log
grep -h "first rejected\|nothing to publish\|^not confirmed\|compared what is emitted\|accepted by the compiled comparison" out/log | sed "s|$P/||g"
# Root and derived indeterminate rows of the verify record (cause, file:line, node):
grep -ho '"what": "[^"]*"' out/rounds/round-*.json 2>/dev/null | sort | uniq -c | grep -v '"what": ""'
