#!/usr/bin/env bash
# Probe: programs that `slip migrate run` with the flags below publishes while
# g++ reads the image differently (7 before the move, 50 after).
#   usage: zz_review857.sh <slip binary> <clang++-19> <g++> <work directory>
set -eu
export SLIP_HARNESS=1
slip=$1 clang=$2 gxx=$3 work=$4

program() { # name; reads dep.h and m.cpp from the two files already written
  local d=$work/$1
  : >"$d/policy"
  printf '[{"directory":"%s","file":"m.cpp","command":"%s -std=c++20 -c m.cpp"}]\n' \
    "$d/src" "$clang" >"$d/cdb.json"
  "$slip" migrate run -j 1 --from legacy --to acme --judge-rounds 40 \
    --judged-control --closed-world --outcome-digest only \
    --policy "$d/policy" --db "$d/cdb.json" --owned "$d/src" --readonly "$d/src/dep" \
    --store "$d/store" --summary "$d/summary.json" --relative-to "$d/src" \
    --patch "$d/final.patch" --vfs "$d/vfs.json" >"$d/out.log" 2>&1
  mkdir -p "$d/image"
  cp -r "$d/src/." "$d/image/"
  patch -s -p0 -d "$d/image" <"$d/final.patch"
  for side in src image; do
    "$gxx" -std=c++20 -w "$d/$side/m.cpp" -o "$d/$side.bin"
    rc=0; "$d/$side.bin" || rc=$?
    echo "$1 $side: $rc"
  done
}

# 1. tests/common/failed_lookup.rs, behind_a_failed_operand: requires_clause
mkdir -p "$work/requires_clause/src/dep"
cat >"$work/requires_clause/src/dep/dep.h" <<'P'
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T> constexpr int h(int) requires requires { miss(T()) + hit(T()); } { return 9; }
template <class T> constexpr int h(...) { return 7; }
template <class T> struct X { static constexpr int v = h<T>(0); };
P
cat >"$work/requires_clause/src/m.cpp" <<'P'
#include "dep/dep.h"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
P
program requires_clause

# 2. the same header with the concept in place of the two h
mkdir -p "$work/concept/src/dep"
head -n 7 "$work/requires_clause/src/dep/dep.h" >"$work/concept/src/dep/dep.h"
cat >>"$work/concept/src/dep/dep.h" <<'P'
template <class T> concept A = requires { miss(T()) + hit(T()); };
template <class T> struct X { static constexpr int v = A<T> ? 9 : 7; };
P
cp "$work/requires_clause/src/m.cpp" "$work/concept/src/m.cpp"
program concept

# 3. lost_calls.rs, TO_MEMBER and USES_TO_MEMBER
mkdir -p "$work/pointer_to_member/src/dep"
cat >"$work/pointer_to_member/src/dep/dep.h" <<'P'
#pragma once
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
namespace acme { int hit(const K<int> &); }
int hit(...);
template <class T> T &&dv();
template <class T> struct W { char c[sizeof(hit(dv<T>()))]; };
template <class T, class U>
concept C = requires (T t, U u) { static_cast<T &&>(t).foo(static_cast<U &&>(u)); };
P
cat >"$work/pointer_to_member/src/m.cpp" <<'P'
#include "dep/dep.h"
namespace legacy { struct E { int v; }; }
bool q = C<legacy::E, int W<legacy::E>::*>;
int *first = &St<long>::v;
int *second = &St<int>::v;
int main() { return n; }
P
program pointer_to_member
