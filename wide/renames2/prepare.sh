#!/usr/bin/env bash
# prepare.sh ROOT
#
# After wide/make-wide.sh: the joined database of all four clang sections
# (ROOT/wide/clang.json), the owned paths (ROOT/wide/owned.txt), and a git
# repository at ROOT that tracks src/clang and build/tools/clang without the
# CMake files and without build/tools/clang/test.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"
python3 -I "$here/../sections.py" "$ROOT/wide/compile_commands.json" "$ROOT/wide/sections"
mkdir -p "$ROOT/wide/join"
python3 -I "$here/../all/join.py" "$ROOT" "$ROOT/wide/join"
cp "$ROOT/wide/join/section.json" "$ROOT/wide/clang.json"
cp "$ROOT/wide/join/owned.txt" "$ROOT/wide/owned.txt"
cd "$ROOT"
git init -q -b main .
git config user.name stand-in; git config user.email stand-in@users.noreply.github.com
git config core.autocrlf false; git config gc.auto 0
b=build  # the stand-in's own directory of generated files
printf '%s\n' '/wide/' '/src/*' '!/src/clang/' "/$b/*" "!/$b/tools/" "/$b/tools/*" "!/$b/tools/clang/" \
  "/$b/tools/clang/test/" 'CMakeFiles/' 'cmake_install.cmake' "/$b/**/Makefile" "/$b/**/CTestTestfile.cmake" > .git/info/exclude
git add -A .
git commit -qm "The stand-in as wide/make-wide.sh makes it"
echo "tree $(git rev-parse 'HEAD^{tree}'), $(git ls-files | wc -l) files"
