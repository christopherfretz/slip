#!/bin/bash
# run.sh <slip> <column switch> <out dir> <database.json> <declared.decl> <root> <post> [parse options...]
# One closure verification of a finished image under one column (switches: see README). JOBS: processes, default 12.
# <root> is the tree before the move and <post> the same tree after it. The parse options must be those with which the declaration was made
# (for example the --unobserved entries). The report is <out dir>/report.json; the verdicts of each reader stay in <out dir>/store.
set -u
S=$1; export ZZ_MUT=$2 SLIP_HARNESS=1; L=$3 DB=$4 D=$5 R=$6 C=$7; shift 7; mkdir -p "$L"; J=${JOBS:-12}
"$S" parse -j "$J" --db "$DB" "$@" --store "$L/store" > "$L/parse.log" 2>&1
P=$(awk '/^plan /{print $2;exit}' "$L/parse.log"); echo "plan $P"
"$S" verify -j "$J" --plan "$P" --declared "$D" --root "$R" --post "$C" --store "$L/store" --report "$L/report.json" --findings 1000000 > "$L/verify.log" 2>&1
echo "verify rc $?"
