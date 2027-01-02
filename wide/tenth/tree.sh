#!/usr/bin/env bash
# tree.sh ROOT RENAMES2 DIR
#
# The stand-in of the tenth pass: wide/ninth/tree.sh (the twenty renames, the nineteen hand edits), then the three renames that
# rename-three.sh made with `slip rename` (hand/0020), one commit. After make-wide.sh and prepare.sh of probes/wide-renames-2.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"
bash "$here/../ninth/tree.sh" "$@"
git -C "$ROOT" apply --index "$here"/hand/0020-*.patch || { echo "does not apply: 0020: STOP" >&2; exit 1; }
git -C "$ROOT" commit -qm 'LiveVariables, Interpreter and Dependence of clang are ClangLiveVariables, ClangInterpreter and ClangDependence'
