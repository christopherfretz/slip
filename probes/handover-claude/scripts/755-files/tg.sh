#!/bin/bash
# tablegen for the after sides: the tool built from the unchanged sources; its output gets the harness rename
$BUILD/755-accept/gcc-before/bin/llvm-tblgen "$@" || exit $?
while [ $# -gt 0 ]; do [ "$1" = -o ] && { python3 $BUILD/755-accept/ren.py llvm mason "$2" >/dev/null; exit $?; }; shift; done
