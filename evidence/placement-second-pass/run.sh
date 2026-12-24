#!/bin/sh
# run.sh <slip> <no-loss|lost-reader> <work directory, new> [standard] [passes]
# Runs one program with the judged engine, placement assumptions and, by default, four passes.
set -eu
slip=$1 program=$2 work=$3 std=${4:-c++20} passes=${5:-4}
here=$(cd "$(dirname "$0")" && pwd)
mkdir "$work"
work=$(cd "$work" && pwd)
mkdir "$work/src"
cp "$here/$program"/*.cpp "$here/$program"/*.h "$work/src"
src=$work/src sep='['
for unit in "$src"/*.cpp; do
    case $program/${unit##*/} in
        no-loss/m.cpp | no-loss/b.cpp) flag='"-UA6_SCOPE",' ;;
        lost-reader/b.cpp) flag='"-ULIVE",' ;;
        lost-reader/n.cpp) flag='"-DWP217_FALLBACK=namespace",' ;;
        *) flag= ;;
    esac
    printf '%s{"directory":"%s","file":"%s","arguments":["clang++-19","-std=%s",%s"-I%s","-c","%s"]}\n' \
        "$sep" "$src" "$unit" "$std" "$flag" "$src" "$unit"
    sep=,
done > "$work/compile_commands.json"
echo ']' >> "$work/compile_commands.json"
exec "$slip" migrate run --from legacy --to acme -j 1 \
    --judged-control --judge-rounds 40 --closed-world --placement-assumptions --passes "$passes" \
    --policy "$here/$program/policy" --db "$work/compile_commands.json" --owned "$src" \
    --store "$work/store" --summary "$work/summary" --relative-to "$src" --patch "$work/patch"
