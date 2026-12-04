#!/bin/bash
# usage: gen-sweep.sh <names-file> <out-dir>
# One probe per attribute name: pre plain namespace, post the namespace opening carrying __attribute__((NAME)).
# names-file: the Kiln attr_triage class B/C names that clang++-19 rejects (hard error) on a namespace opening.
while read n; do
  mkdir -p $2/$n/pre $2/$n/post
  printf 'namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n' > $2/$n/pre/m.cpp
  printf 'namespace acme __attribute__((%s)) { int a() { return 1; } }\nint u() { return acme::a(); }\n' "$n" > $2/$n/post/m.cpp
done < $1
