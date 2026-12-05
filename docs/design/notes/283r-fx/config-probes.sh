#!/bin/sh
# Design 283r probes: clang's default configuration files, and what Kiln's
# driver says of the flags that name them. Usage:
#   config-probes.sh <work dir (created)> [<kiln++>]
set -u
fx=$(cd "$(dirname "$0")" && pwd)
work=$1; kiln=${2:-}
mkdir "$work" || exit 2
work=$(cd "$work" && pwd)
mkdir "$work/farm" "$work/tmp"
ln -s /usr/lib/llvm-19/bin/clang++ "$work/farm/clang++"
cp "$fx/cfg-farm/clang++.cfg" "$work/farm/clang++.cfg"
printf 'int x = 0;\n#ifdef FROM_CFG\n#error a default configuration file was read\n#endif\n' >"$work/a.cpp"
report() { grep -E '^(InstalledDir|Configuration file):|: error: ' | sed "s#$work#<work>#g" | tr '\n' ';'; echo; }
cd "$work" || exit 2
echo "P1 /usr/bin/clang++-19 -v:"; env -i TMPDIR="$work/tmp" /usr/bin/clang++-19 -v -fsyntax-only a.cpp 2>&1 | report
echo "P2 farm/clang++ -v (a link to the driver; clang takes its installation from the real path):"; env -i TMPDIR="$work/tmp" farm/clang++ -v -fsyntax-only a.cpp 2>&1 | report
echo "P3 farm/clang++ -no-canonical-prefixes -v:"; env -i TMPDIR="$work/tmp" farm/clang++ -no-canonical-prefixes -v -fsyntax-only a.cpp 2>&1 | report
echo "P4 P3 with --no-default-config first:"; env -i TMPDIR="$work/tmp" farm/clang++ --no-default-config -no-canonical-prefixes -v -fsyntax-only a.cpp 2>&1 | report
echo "P5 P3 with CLANG_NO_DEFAULT_CONFIG=1 in the environment:"; env -i CLANG_NO_DEFAULT_CONFIG=1 TMPDIR="$work/tmp" farm/clang++ -no-canonical-prefixes -v -fsyntax-only a.cpp 2>&1 | report
echo "P6 --no-default-config --config=<work>/farm/clang++.cfg (a named file is still read):"; env -i TMPDIR="$work/tmp" /usr/bin/clang++-19 --no-default-config --config="$work/farm/clang++.cfg" -v -fsyntax-only a.cpp 2>&1 | report
echo "P7 --config-user-dir=<work>/farm:"; env -i TMPDIR="$work/tmp" /usr/bin/clang++-19 --config-user-dir="$work/farm" -v -fsyntax-only a.cpp 2>&1 | report
echo "P8 P7 with CLANG_NO_DEFAULT_CONFIG=1:"; env -i CLANG_NO_DEFAULT_CONFIG=1 TMPDIR="$work/tmp" /usr/bin/clang++-19 --config-user-dir="$work/farm" -v -fsyntax-only a.cpp 2>&1 | report
if [ -n "$kiln" ]; then
    printf 'int x = 0;\n' >"$work/ok.cpp"
    for f in --no-default-config -no-canonical-prefixes "--config=$work/farm/clang++.cfg" "--config-user-dir=$work/farm" "--config-system-dir=$work/farm" "-B$work/farm" -fuse-ld=lld; do
        out=$(TMPDIR="$work/tmp" "$kiln" "$f" -fsyntax-only ok.cpp 2>&1); rc=$?
        echo "K kiln++ $f -fsyntax-only ok.cpp: exit $rc $(echo "$out" | head -1)" | sed "s#$work#<work>#g"
    done
fi
