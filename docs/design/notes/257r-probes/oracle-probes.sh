#!/bin/bash
# Design 257r probes: the oracle's spawn shape and identity. Run from this directory.
# Everything is written under ./work (removed and remade by explicit path).
set -u
here=$(cd "$(dirname "$0")" && pwd)
w="$here/work"
mkdir -p "$w/tmp" "$w/cfg" "$w/res/include" "$w/zz_rel" "$w/wrap" "$w/wrap6a" "$w/wrap6b" "$w/link"
: > "$w/empty.cpp"
REAL=/usr/bin/clang++-19
list() { sed -n '/#include <...> search starts here:/,/End of search list./p'; }
shape() { # the oracle's spawn: exact environment, --no-default-config, then the command
  ( cd "$w" && env -i TMPDIR="$w/tmp" "$1" --no-default-config "${@:2}" -fsyntax-only -fno-crash-diagnostics ); }

echo "== P1 hermetic spawn prints the same list as a plain one"
plain=$( cd "$w" && $REAL -x c++ -v -fsyntax-only empty.cpp 2>&1 | list )
herm=$( shape $REAL -x c++ -v empty.cpp 2>&1 | list )
[ "$plain" = "$herm" ] && echo "P1 same" || echo "P1 DIFFER"
echo "$herm"

echo "== P2 the builtin slot is what -nobuiltininc removes, for both libraries"
for lib in "" "-stdlib=libc++"; do
  a=$( shape $REAL $lib -x c++ -v empty.cpp 2>&1 | list )
  b=$( shape $REAL $lib -nobuiltininc -x c++ -v empty.cpp 2>&1 | list )
  echo "[$lib] removed by -nobuiltininc:"; diff <(echo "$a") <(echo "$b") | grep '^[<>]'
done

echo "== P3 --no-default-config turns a default config file off"
printf -- '-DZZ_FROM_CFG=1\n' > "$w/cfg/clang++.cfg"
printf '#ifdef ZZ_FROM_CFG\n#error cfg read\n#endif\n' > "$w/cfg.cpp"
( cd "$w" && $REAL --config-user-dir="$w/cfg" -fsyntax-only cfg.cpp >/dev/null 2>&1; echo "with default config: rc=$? (1 = file read)" )
( cd "$w" && $REAL --no-default-config --config-user-dir="$w/cfg" -fsyntax-only cfg.cpp >/dev/null 2>&1; echo "--no-default-config: rc=$? (0 = not read)" )
( cd "$w" && CLANG_NO_DEFAULT_CONFIG=1 $REAL --config-user-dir="$w/cfg" -fsyntax-only cfg.cpp >/dev/null 2>&1; echo "CLANG_NO_DEFAULT_CONFIG=1: rc=$?" )

echo "== P4 the exact environment drops every include variable"
: > "$w/zz_rel/only_rel.h"; printf '#include <only_rel.h>\n' > "$w/rel.cpp"
( cd "$w" && CPATH=zz_rel $REAL -fsyntax-only rel.cpp >/dev/null 2>&1; echo "inherited CPATH=zz_rel: rc=$? (0 = wrong accept)" )
( cd "$w" && export CPATH=zz_rel CPLUS_INCLUDE_PATH=zz_rel CCC_OVERRIDE_OPTIONS='+-Izz_rel'; env -i TMPDIR="$w/tmp" $REAL --no-default-config rel.cpp -fsyntax-only >/dev/null 2>&1; echo "exact environment: rc=$? (1 = right reject)" )

echo "== P5 identity: a wrapper is not the selected LLVM's clang++"
KILN_CLANGXX=/usr/lib/llvm-19/bin/clang++   # Kiln: Toolchain::find_tool(Tool::Linker)
for flags in "-nobuiltininc" "-resource-dir $w/res" "-DX=1" "-include /dev/null" "-fms-extensions"; do
  printf '#!/bin/sh\nexec %s %s "$@"\n' "$REAL" "$flags" > "$w/wrap/clang++-19"; chmod +x "$w/wrap/clang++-19"
  a=$(readlink -f "$w/wrap/clang++-19"); b=$(readlink -f $KILN_CLANGXX)
  [ "$a" = "$b" ] && echo "wrapper [$flags]: SAME FILE (bad)" || echo "wrapper [$flags]: refused ($a is not $b)"
done
printf '#!/bin/sh\nCPATH=zz_rel exec %s "$@"\n' "$REAL" > "$w/wrap/clang++-19"
echo "env wrapper: $(readlink -f "$w/wrap/clang++-19") is not $(readlink -f $KILN_CLANGXX)"
echo "real: $(readlink -f $REAL) == $(readlink -f $KILN_CLANGXX)"
# NEVER write through this link: it names the system compiler (a first version of this script did, see README).
ln -sfn "$REAL" "$w/link/clang++-19"; echo "symlink to the real one: $(readlink -f "$w/link/clang++-19")"

echo "== P6 what the hermetic spawn does not see without identity (why both are needed)"
printf '#!/bin/sh\nexec %s -nobuiltininc "$@"\n' "$REAL" > "$w/wrap6a/clang++-19"; chmod +x "$w/wrap6a/clang++-19"
a=$( shape "$w/wrap6a/clang++-19" -x c++ -v empty.cpp 2>&1 | list )
b=$( shape "$w/wrap6a/clang++-19" -nobuiltininc -x c++ -v empty.cpp 2>&1 | list )
[ "$a" = "$b" ] && echo "wrapper -nobuiltininc: the slot is empty (the list comparison alone also fails it)"
printf '#!/bin/sh\nexec %s -DZZ=1 "$@"\n' "$REAL" > "$w/wrap6b/clang++-19"
chmod +x "$w/wrap6b/clang++-19"
a2=$( shape "$w/wrap6b/clang++-19" -x c++ -v empty.cpp 2>&1 | list )
[ "$a2" = "$herm" ] && echo "wrapper -DZZ=1: lists equal; only identity refuses it"

echo "== P7 cost of the four oracle spawns"
time ( for t in "" "-nobuiltininc" "-stdlib=libc++" "-stdlib=libc++ -nobuiltininc"; do shape $REAL $t -x c++ -v empty.cpp >/dev/null 2>&1; done )
