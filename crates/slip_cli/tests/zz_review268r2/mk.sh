#!/bin/bash
# usage: mk.sh <name> <flags-or-empty> <post-source> [pre-source]
# default pre: plain legacy namespace with a() called from u().
d=$(dirname "$0")/$1; mkdir -p $d/pre $d/post
pre=${4:-'namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n'}
printf "$pre" > $d/pre/m.cpp; printf "$3" > $d/post/m.cpp
if [ -n "$2" ]; then echo "$2" > $d/flags; else rm -f $d/flags; fi
