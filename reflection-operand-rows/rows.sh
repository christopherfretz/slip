#!/bin/sh
# usage: sh rows.sh <absolute path of kiln++>
# Writes the written-reference rows of every program beside it, as <program>.rows
cd "$(dirname "$0")/programs" || exit 1
for p in *.cpp; do
  "$1" -std=c++26 -freflection -fsyntax-only -fkiln-dump-written-refs "$p" > "${p%.cpp}.rows" 2>&1 || echo "$p: rejected"
done
