#!/bin/bash
# usage: run.sh <label> [VAR=val ...] -- cargo args
Z=$W
export CARGO_TARGET_DIR=$Z/target
source <root>/scripts/env.sh >/dev/null 2>&1
label=$1; shift
export WRAPLOG=$Z/$label.wraplog
: > $WRAPLOG
unset CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER
while [ "$1" != "--" ]; do export "$1"; shift; done; shift
[ -n "$PATHADD" ] && export PATH="$PATHADD:$PATH"
cd $Z/ws
cargo "$@" > $Z/$label.out 2> $Z/$label.err
echo "exit=$?" > $Z/$label.status
