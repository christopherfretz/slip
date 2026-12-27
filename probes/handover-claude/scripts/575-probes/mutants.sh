#!/bin/bash
# mutants.sh <out dir> <SLIP_MUT words> [case...]: every case (and the original probe) under one set of lifted refusals,
# with Kiln's records of both images written to <out>/dump/<case>.
cd $BUILD/briefs/575-probes; O=$1; export SLIP_MUT=$2; shift 2; mkdir -p "$O"
cases=${@:-$(python3 -c 'import cases; print(*cases.C)')}
for c in $cases; do
  export SLIP_MUT_DUMP=$PWD/$O/dump/$c; mkdir -p "$SLIP_MUT_DUMP"
  python3 hand575.py ./slip-mut "$O/hand" "$c" | grep -A1 "^==" 
done
export SLIP_MUT_DUMP=$PWD/$O/dump/orig; mkdir -p "$SLIP_MUT_DUMP"
echo "== orig"; ./run575.sh $PWD/slip-mut $PWD/w/orig "-$(basename $O)" | grep -E "^observer (verified|mismatch)|^mismatch|^not_waived|^finding|verify exit"
