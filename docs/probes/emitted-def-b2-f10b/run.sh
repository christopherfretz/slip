#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

if [ "$#" -gt 0 ]; then
  COMPILERS=("$@")
else
  COMPILERS=()
  for c in clang++-22 clang++-21 clang++-20 clang++-19 clang++ g++-13 g++-14; do
    if command -v "$c" >/dev/null 2>&1; then
      COMPILERS+=("$c")
    fi
  done
fi

if [ "${#COMPILERS[@]}" -eq 0 ]; then
  echo "No compilers found; pass compiler names as arguments." >&2
  exit 1
fi

for c in "${COMPILERS[@]}"; do
  echo "compiler $c: $("$c" --version | head -n 1)"
done
echo

run_one() {
  local cc="$1" std="$2" opt="$3" bin="$4"
  shift 4
  if ! "$cc" -std="$std" "$opt" "$@" -o "$bin" 2>"$TMP/err.txt"; then
    echo "fail"
    return
  fi
  set +e
  "$bin"
  local rc=$?
  set -e
  echo "$rc"
}

printf "%-14s %-6s %-4s" "case" "std" "opt"
for c in "${COMPILERS[@]}"; do
  printf " | %-12s" "$c"
done
printf "\n"

for case_name in b2 f10b_nontemp f10b_temp; do
  for std in c++17 c++20 c++23; do
    for opt in -O0 -O2; do
      printf "%-14s %-6s %-4s" "$case_name" "$std" "$opt"
      for c in "${COMPILERS[@]}"; do
        if [ "$case_name" = "b2" ]; then
          pre_rc="$(run_one "$c" "$std" "$opt" "$TMP/a.out" "$DIR/$case_name/pre/b2.cpp")"
          post_rc="$(run_one "$c" "$std" "$opt" "$TMP/b.out" "$DIR/$case_name/post/b2.cpp")"
        else
          pre_rc="$(run_one "$c" "$std" "$opt" "$TMP/a.out" "$DIR/$case_name/pre/f10b.cpp" "$DIR/$case_name/pre/f10b2.cpp")"
          post_rc="$(run_one "$c" "$std" "$opt" "$TMP/b.out" "$DIR/$case_name/post/f10b.cpp" "$DIR/$case_name/post/f10b2.cpp")"
        fi
        printf " | %-12s" "${pre_rc}/${post_rc}"
      done
      printf "\n"
    done
  done
done
