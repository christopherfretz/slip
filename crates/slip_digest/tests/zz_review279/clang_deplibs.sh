#!/bin/bash
# usage: clang_deplibs.sh <shapes dir> <out dir>
R=$1; O=$2; mkdir -p "$O"
for d in "$R"/*/; do n=$(basename "$d"); f="$d/t.cpp"
  args=$(sed -n 's#^// args: ##p' "$f")
  if /usr/lib/llvm-19/bin/clang++ -std=c++20 --target=x86_64-unknown-linux-gnu $args -I"$d" -c "$f" -o "$O/$n.o" 2>"$O/$n.err"; then
    libs=$(/usr/lib/llvm-19/bin/llvm-readobj --dependent-libraries "$O/$n.o" 2>/dev/null | sed -n 's/^ *Library *{ *//; s/ *}$//p; s/^ *Library: *//p' | tr '\n' ',')
    raw=$(/usr/lib/llvm-19/bin/llvm-readobj --dependent-libraries "$O/$n.o" | grep -v -E "^$|File:|Format:|Arch:|AddressSize:|LoadName:" | tr -s ' \n' ' ')
    w=$(grep -c "warning" "$O/$n.err")
    echo "$n | ok | warn=$w | $raw"
  else echo "$n | CLANG-ERROR | $(grep -m1 error "$O/$n.err" | sed 's#.*error: ##')"; fi
done
