#!/bin/bash
# all.sh <slip> <out dir> <log> [run.py case prefixes...]: run.py over the cases, 4 at a time, output joined in case order.
. $ENV_FILE; cd "$(dirname "$0")" || exit 1
slip=$1 out=$2 log=$3; shift 3; mkdir -p "$out/logs"
[ $# = 0 ] && set -- $(ls cases)
printf '%s\n' "$@" | xargs -P 4 -I{} sh -c 'python3 run.py '"$slip $out"' ={} > '"$out"'/logs/{}.txt 2>&1'
for c in "$@"; do cat "$out/logs/$c.txt"; done > "$log"
