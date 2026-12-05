#!/bin/sh
# Design 283r probes: what reaches a cmake/make build of a tiny project, and
# what a constructed environment stops. Usage: build-probes.sh <work dir>
# (a new directory this script creates; nothing else is written).
# Never reads the host's jobserver fifo: it makes its own.
set -u
fx=$(cd "$(dirname "$0")" && pwd)
work=$1
mkdir "$work" || exit 2
work=$(cd "$work" && pwd)
cxx=/usr/bin/clang++-19
cc=/usr/bin/clang-19
base="PATH=/usr/bin:/bin TMPDIR=$work/tmp PYTHONDONTWRITEBYTECODE=1"
mkdir "$work/tmp"
n=0
# run <label> <project> <configure-env> <build-env>  (env words, space separated)
run() {
    n=$((n + 1)); b="$work/b$n"; mkdir "$b"
    if ! (cd "$b" && env -i $3 cmake -S "$fx/$2" -B "$b" -G "Unix Makefiles" \
            -DCMAKE_C_COMPILER="${CCX:-$cc}" -DCMAKE_CXX_COMPILER="${CXXX:-$cxx}" >"$b/configure.log" 2>&1); then
        echo "$1: configure FAILED"; return
    fi
    (cd "$b" && env -i $4 make all >"$b/build.log" 2>&1); rc=$?
    exe=no; [ -x "$b/fx" ] && exe=yes
    keys=$( (tr '\0' '\n' <"$b/rule-env.bin") 2>/dev/null | sed 's/=.*//' | sort | tr '\n' ' ')
    echo "$1: make exit $rc, executable built: $exe, rule environment keys: ${keys:-(no rule ran)}"
}
echo "== A. the caller's MAKEFLAGS, verbatim (re-check 1 WA-1), on a project that cannot compile"
run "A1 MAKEFLAGS unset" proj-bad "$base" "$base"
run "A2 MAKEFLAGS=n" proj-bad "$base" "$base MAKEFLAGS=n"
run "A3 MAKEFLAGS=i" proj-bad "$base" "$base MAKEFLAGS=i"
run "A4 MAKEFLAGS=k" proj-bad "$base" "$base MAKEFLAGS=k"
run "A5 MAKEFLAGS=--ignore-errors" proj-bad "$base" "$base MAKEFLAGS=--ignore-errors"
run "A6 MAKEFLAGS=t (touch)" proj-bad "$base" "$base MAKEFLAGS=t"
run "A7 MAKEFLAGS=q" proj-bad "$base" "$base MAKEFLAGS=q"
echo "== B. the same on a project that compiles: injected flags"
run "B1 MAKEFLAGS unset" proj-ok "$base" "$base"
n=$((n + 1)); b="$work/b$n"; mkdir "$b"
(cd "$b" && env -i $base cmake -S "$fx/proj-ok" -B "$b" -G "Unix Makefiles" -DCMAKE_C_COMPILER=$cc -DCMAKE_CXX_COMPILER=$cxx >"$b/configure.log" 2>&1)
(cd "$b" && env -i $base MAKEFLAGS='-- CXX_FLAGS=-DINJECTED' make all >"$b/build.log" 2>&1); echo "B2 MAKEFLAGS='-- CXX_FLAGS=-DINJECTED': make exit $?, $(grep -c 'error: flags were injected' "$b/build.log") injected-flag error(s)"
echo "== C. a constructed MAKEFLAGS: only the jobserver word, from a fifo this script made"
mkfifo "$work/js.fifo"; exec 9<>"$work/js.fifo"; printf '+' >&9
run "C1 bad project, jobserver only" proj-bad "$base" "$base MAKEFLAGS=--jobserver-auth=fifo:$work/js.fifo"
run "C2 good project, jobserver only" proj-ok "$base" "$base MAKEFLAGS=--jobserver-auth=fifo:$work/js.fifo"
left=$(dd bs=1 count=8 iflag=nonblock <&9 2>/dev/null | wc -c); echo "C3 tokens back in the fifo: $left of 1"
exec 9>&-
echo "== D. default configuration files beside the driver (re-check 1 SF-2)"
farm="$work/farm"; mkdir "$farm"; ln -s /usr/lib/llvm-19/bin/clang++ "$farm/clang++"; ln -s /usr/lib/llvm-19/bin/clang "$farm/clang"
cp "$fx/cfg-farm/clang++.cfg" "$farm/clang++.cfg"
printf 'int x;\n' >"$work/empty.cpp"
echo "D0 the link elsewhere reports: $(env -i TMPDIR=$work/tmp "$farm/clang++" -no-canonical-prefixes -v -fsyntax-only "$work/empty.cpp" 2>&1 | grep -E '^(InstalledDir|Configuration file):' | tr '\n' ';')"
echo "D0 with CLANG_NO_DEFAULT_CONFIG=1: $(env -i CLANG_NO_DEFAULT_CONFIG=1 TMPDIR=$work/tmp "$farm/clang++" -no-canonical-prefixes -v -fsyntax-only "$work/empty.cpp" 2>&1 | grep -E '^(InstalledDir|Configuration file):' | tr '\n' ';')"
CCX="$farm/clang" CXXX="$farm/clang++"
run "D1 build, the link elsewhere as the driver, flags as cmake gives them" proj-ok "$base" "$base"
run "D2 the same with CLANG_NO_DEFAULT_CONFIG=1 in the constructed environment" proj-ok "$base CLANG_NO_DEFAULT_CONFIG=1" "$base CLANG_NO_DEFAULT_CONFIG=1"
CCX= CXXX=
echo "== E. the linker the identified driver runs is the first ld on PATH"
mkdir "$work/fakebin"; printf '#!/bin/sh\nexit 0\n' >"$work/fakebin/ld"; chmod +x "$work/fakebin/ld"
printf 'int undefined_symbol();\nint main() { return undefined_symbol(); }\n' >"$work/und.cpp"
env -i PATH=/usr/bin:/bin TMPDIR=$work/tmp $cxx --no-default-config "$work/und.cpp" -o "$work/und1" >/dev/null 2>&1; echo "E1 undefined symbol, host PATH: clang exit $?"
env -i PATH=$work/fakebin:/usr/bin:/bin TMPDIR=$work/tmp $cxx --no-default-config "$work/und.cpp" -o "$work/und2" >/dev/null 2>&1; echo "E2 undefined symbol, a silent ld first on PATH: clang exit $?"
env -i PATH=$work/fakebin:/usr/bin:/bin TMPDIR=$work/tmp $cxx --no-default-config -fuse-ld=lld "$work/und.cpp" -o "$work/und3" >/dev/null 2>&1; echo "E3 the same with -fuse-ld=lld: clang exit $?"
env -i TMPDIR=$work/tmp $cxx --no-default-config -fuse-ld=lld -v "$work/und.cpp" -o "$work/und4" 2>&1 | grep -o '^ "[^"]*ld.lld"' | sed 's/^/E4 the linker -fuse-ld=lld runs, no PATH:/'
echo "== F. other variables of the caller that change the verdict when the environment is inherited"
run "F1 GNUMAKEFLAGS=n at make, bad project" proj-bad "$base" "$base GNUMAKEFLAGS=n"
printf 'all:\n\t@true\n' >"$work/extra.mk"
run "F2 MAKEFILES=<a makefile whose first target does nothing>, bad project" proj-bad "$base" "$base MAKEFILES=$work/extra.mk"
n=$((n + 1)); b="$work/b$n"; mkdir "$b"
(cd "$b" && env -i $base CXXFLAGS=-DINJECTED cmake -S "$fx/proj-ok" -B "$b" -G "Unix Makefiles" -DCMAKE_C_COMPILER=$cc -DCMAKE_CXX_COMPILER=$cxx >"$b/configure.log" 2>&1)
(cd "$b" && env -i $base make all >"$b/build.log" 2>&1); echo "F3 CXXFLAGS=-DINJECTED at configure only: make exit $?, $(grep -c 'error: flags were injected' "$b/build.log") injected-flag error(s)"
n=$((n + 1)); b="$work/b$n"; mkdir "$b"
(cd "$b" && env -i $base CCC_OVERRIDE_OPTIONS=+-DINJECTED cmake -S "$fx/proj-ok" -B "$b" -G "Unix Makefiles" -DCMAKE_C_COMPILER=$cc -DCMAKE_CXX_COMPILER=$cxx >"$b/configure.log" 2>&1)
(cd "$b" && env -i $base CCC_OVERRIDE_OPTIONS=+-DINJECTED make all >"$b/build.log" 2>&1); echo "F4 CCC_OVERRIDE_OPTIONS=+-DINJECTED at make: make exit $?, $(grep -c 'error: flags were injected' "$b/build.log") injected-flag error(s)"
echo "== G. a fifo path with blanks, rendered into MAKEFLAGS as it is, splits into words"
d="$work/d -- CXX_FLAGS=-DINJECTED z"; mkdir "$d"; mkfifo "$d/js.fifo"
n=$((n + 1)); b="$work/b$n"; mkdir "$b"
(cd "$b" && env -i $base cmake -S "$fx/proj-ok" -B "$b" -G "Unix Makefiles" -DCMAKE_C_COMPILER=$cc -DCMAKE_CXX_COMPILER=$cxx >"$b/configure.log" 2>&1)
(cd "$b" && env -i $base MAKEFLAGS="--jobserver-auth=fifo:$d/js.fifo" make all >"$b/build.log" 2>&1); echo "G1 the fifo is <work>/d -- CXX_FLAGS=-DINJECTED z/js.fifo, good project: make exit $?; make says: $(grep -E 'cannot open jobserver|No rule' "$b/build.log" | sed "s#$work#<work>#g" | tr '\n' ';')"
