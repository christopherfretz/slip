#!/bin/sh
set -eu
here=$(pwd)
gccdir="/usr/lib/gcc/$(uname -m)-linux-gnu/13"
test ! -e store
g++-13 -std=gnu++23 -DNDEBUG -fsyntax-only reader.cpp
printf '[{"directory":"%s","file":"reader.cpp","arguments":["/usr/bin/g++-13","--gcc-install-dir=%s","-std=gnu++23","-DNDEBUG","-c","reader.cpp","-o","reader.o"]}]\n' "$here" "$gccdir" > compile_commands.json
slip plan --closed-world --db compile_commands.json --store store -j 1 > plan.log
id=$(awk '$1=="plan" {print $2}' plan.log)
slip rename --plan "$id" --store store --from example::old_name --to new_name \
  --kind function --dependent offer --owned reader.cpp --write \
  --report report.json --relative-to "$here" --findings 10000 --locate 10000 -j 1 --memory 9G
