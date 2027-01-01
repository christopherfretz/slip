#!/usr/bin/env bash
# tests.sh ROOT WORK SECONDS [TARGET...]: after build.sh: builds clang's unit tests, then runs the programs for SECONDS at most.
# TARGET: the programs in place of all (to try the script, or to run one program of the unmoved tree).
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")" W="$(realpath "$2")" T="$3" B="$(realpath "$1")/build"; shift 3; [ "$#" -gt 0 ] || set -- ClangUnitTests
say() { echo "$(date -u +%H:%M:%S) $*" | tee -a "$W/steps.txt"; }
tm_build make -C "$B" -k --output-sync=target "$@" > "$W/tests.log" 2>&1; say "make -k $*: exit $?"
python3 -I "$here/built.py" "$B" "$W/tests.log" "$W/began" tests > "$W/test-objects.md" 2>&1; head -1 "$W/test-objects.md"
k="${TEST_SLOTS:-$(tm_slots 1024)}"  # a fixed count WAITS until so many slots are free: small while anything else runs
tm_fixed "$k" sh -c 'exec python3 -I "$@" "${TM_JOBS_SLOTS:-1}"' _ "$here/run-tests.py" "$B" "$W/began" "$W/ran" "$T" > "$W/tests.md" 2> "$W/tests.err"
say "tests: $(head -1 "$W/tests.md")"
