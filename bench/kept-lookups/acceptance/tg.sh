#!/bin/bash
# tablegen for the after sides: the tool built from the unchanged sources; its output gets the harness rename
@ACCEPT@/gcc-before/bin/llvm-min-tblgen "$@" || exit $?
while [ $# -gt 0 ]; do [ "$1" = -o ] && { python3 @ACCEPT@/ren.py llvm mason "$2" >/dev/null; exit $?; }; shift; done
