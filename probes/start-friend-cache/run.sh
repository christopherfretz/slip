#!/usr/bin/env bash
# run.sh <slip> [part of a name]: moves `legacy` to `acme` in every program, at
# C++20 and C++23, in the ordinary mode and with the site ladders, and runs what
# is published. The compilers: CLANG (clang++-19) and GXX (g++-14).
# "WRONG" is a published image whose value is not the one before the move.
# Exit status 1 if there is one, or if no program matches.
set -u
slip=$(realpath "${1:?usage: run.sh <slip> [part of a name]}")
part=${2:-}
here=$(cd "$(dirname "$0")" && pwd)
clang=${CLANG:-clang++-19}
gxx=${GXX:-g++-14}
work=$(mktemp -d)
trap 'find "$work" -mindepth 1 -delete; rmdir "$work"' EXIT
export SLIP_HARNESS=1

# value <directory with m.cpp> <directory with d.h> <standard>: "clang/g++"
value() {
    local out= compiler
    for compiler in "$clang" "$gxx"; do
        # clang++ 19 does not finish with this one after the move.
        if [[ $compiler == "$clang" && $1 == *friend-template* ]]; then
            out+=-/
        elif timeout 120 "$compiler" "-std=$3" -w "-I$2" "$1/m.cpp" -o "$1/x" 2>"$1/log"; then
            "$1/x"
            out+=$?/
        else
            out+=invalid/
        fi
    done
    echo "${out%/}"
}

programs=0
wrong=0
for dir in "$here"/*/; do
    name=$(basename "$dir")
    [[ $name == *"$part"* ]] || continue
    for std in c++20 c++23; do
        programs=$((programs + 1))
        w=$work/$name.$std
        mkdir -p "$w"
        cp -r "$dir/src" "$dir/dep" "$w/"
        cp -r "$w/src" "$w/moved"
        sed -i 's/legacy/acme/g' "$w/moved/m.cpp"
        before=$(value "$w/src" "$w/dep" $std)
        line="$name $std: $before, moved by hand $(value "$w/moved" "$w/dep" $std)"
        rm -f "$w/src/x" "$w/src/log"
        printf '[{"directory":"%s","file":"m.cpp","arguments":["clang++","-std=%s","-I%s","-c","m.cpp"]}]' \
            "$w/src" $std "$w/dep" >"$w/db.json"
        for mode in ordinary ladders; do
            options=()
            [[ $mode == ladders ]] && options=(--site-ladders)
            (cd "$w" && "$slip" migrate run --closed-world --db db.json --from legacy --to acme \
                --owned src --readonly dep --store "store-$mode" -j 1 --patch "$mode.patch" \
                --summary "$mode.json" --relative-to src "${options[@]}") >"$w/$mode.log" 2>&1
            code=$?
            if [[ $code != 0 ]]; then
                line+="; $mode: slip exits $code"
            elif [[ -s $w/$mode.patch ]]; then
                cp -r "$w/src" "$w/image-$mode"
                patch -s -p0 -d "$w/image-$mode" <"$w/$mode.patch"
                after=$(value "$w/image-$mode" "$w/dep" $std)
                line+="; $mode: published $after"
                if [[ $after != "$before" ]]; then
                    line+=" WRONG"
                    wrong=$((wrong + 1))
                fi
            else
                line+="; $mode: nothing"
            fi
        done
        echo "$line"
        find "$w" -mindepth 1 -delete
    done
done
echo "$programs programs, $wrong wrong images published"
[[ $programs -gt 0 && $wrong -eq 0 ]]
