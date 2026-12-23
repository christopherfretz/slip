#!/bin/sh
# run.sh <slip> [<work dir>]: moves legacy to acme with `slip migrate run`, and
# prints the exit status before and after the move. CXX_LIST and STD_LIST choose
# the compilers and the standards.
set -eu
slip=$(realpath "$1"); here=$(cd "$(dirname "$0")" && pwd)
work=${2:-$(mktemp -d)}; mkdir -p "$work"; cd "$work"
for std in ${STD_LIST:-c++17 c++20 c++23}; do
  for mode in ordinary ladders; do
    dir="$work/$std-$mode"; mkdir "$dir"; cp -R "$here/before" "$dir/src"
    opts=; [ $mode = ordinary ] || opts='--site-ladders --judge-rounds 10'
    printf '[{"directory":"%s/src","file":"m.cpp","arguments":["clang++-19","-std=%s","-c","m.cpp"]}]' "$dir" "$std" > "$dir/cdb.json"
    (cd "$dir" && SLIP_HARNESS=1 "$slip" migrate run -j 1 --from legacy --to acme --db cdb.json --owned src \
      --readonly src/dep --store store --relative-to src --patch published.patch $opts > log 2>&1) || { cat "$dir/log"; exit 1; }
    if ! [ -s "$dir/published.patch" ]; then echo "$std $mode: nothing published"; continue; fi
    cp -R "$dir/src" "$dir/after"; patch -s -p0 -d "$dir/after" -i "$dir/published.patch"
    for cxx in ${CXX_LIST:-g++-14 clang++-19}; do for opt in -O0 -O2; do
      for image in src after; do
        (cd "$dir/$image" && $cxx -std=$std $opt -w m.cpp -o "../$image.exe"); status=0; "$dir/$image.exe" || status=$?
        eval "$image=\$status"
      done
      echo "$std $mode: published; $cxx $opt $src -> $after"
    done; done
  done
done
