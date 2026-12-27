# run.sh <slip binary> <work dir>: both programs, C++20; JSON summary and text output are kept.
S=$1; W=$2; H=$(cd "$(dirname "$0")" && pwd)
for n in adl-of-local-un adl-of-result-better-un; do
  mkdir -p "$W/$n"; cp -r "$H/$n" "$W/$n/src"; cd "$W/$n" || exit 1
  printf '[{"directory":"%s","file":"%s/m.cpp","arguments":["clang++-19","-std=c++20","-I%s","-c","%s/m.cpp"]}]' "$PWD/src" "$PWD/src" "$PWD/src" "$PWD/src" > src/cdb.json
  SLIP_HARNESS=1 "$S" migrate run --from llvm --to mason -j 1 --judged-control --judge-rounds 40 --db src/cdb.json --owned src --readonly src/dep --store store --summary s.json --relative-to src --patch p --vfs v.json > out.txt 2>&1
  echo "$n exit $?"
done
