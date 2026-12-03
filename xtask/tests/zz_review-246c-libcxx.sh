#!/bin/bash
# Re-check c of WP-246 FR2: the libc++ the `slip` under test parses with is Kiln's
# LLVM selection (llvm-config / llvm-config-N on PATH, /usr/lib/llvm-22 before
# /usr/lib/llvm-19), not the `libc++=` the `host:` line probes at the fixed path
# /usr/lib/llvm-19/include/c++/v1, and not what clang++-19 (the oracle) uses.
# $1 = scratch dir, $2 = a `slip` built from this checkout.
set -u
B=${1:?scratch dir}; S=${2:?slip}
F=$B/llvm-22; mkdir -p $F/bin $F/lib/clang/22 $F/include/c++/v1
for t in opt llc clang++; do ln -sf /usr/lib/llvm-19/bin/$t $F/bin/$t; done
printf '#!/bin/sh\ncase "$1" in --version) echo 22.1.0;; --prefix) echo %s;; *) exec /usr/lib/llvm-19/bin/llvm-config "$@";; esac\n' $F > $F/bin/llvm-config
chmod +x $F/bin/llvm-config
for e in /usr/lib/llvm-19/include/c++/v1/*; do n=$(basename $e); [ "$n" = version ] || ln -sfn $e $F/include/c++/v1/$n; done
cp /usr/lib/llvm-19/include/c++/v1/version $F/include/c++/v1/version
printf '\n#define ZZ_FAKE_LIBCXX 22\n' >> $F/include/c++/v1/version
cd $B && printf '#include <version>\nint zz = ZZ_FAKE_LIBCXX;\n' > libcxx.cpp
printf '[{"directory":"%s","file":"libcxx.cpp","arguments":["clang++","-std=c++20","-stdlib=libc++","-c","libcxx.cpp"]}]' $B > compile_commands.json
$S parse --db compile_commands.json --store $B/st1 >/dev/null 2>&1; echo "slip, default PATH: exit $? (expect 1: undeclared ZZ_FAKE_LIBCXX)"
PATH=$F/bin:$PATH $S parse --db compile_commands.json --store $B/st2 >/dev/null 2>&1; echo "slip, fake llvm-config first on PATH: exit $? (0 = parsed with the other libc++)"
PATH=$F/bin:$PATH clang++-19 -std=c++20 -stdlib=libc++ -fsyntax-only libcxx.cpp >/dev/null 2>&1; echo "clang++-19, same PATH: exit $? (1 = the oracle used llvm-19's libc++)"
