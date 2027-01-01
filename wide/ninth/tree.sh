#!/usr/bin/env bash
# tree.sh ROOT RENAMES2 DIR
#
# The stand-in of the ninth pass: wide/eighth/tree.sh (the renames, the hand edits 1 to 18), then the hand edit 19, one commit.
# After make-wide.sh and prepare.sh of probes/wide-renames-2. The edited generator and the edited generated file are both in 0019.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"
bash "$here/../eighth/tree.sh" "$@"
# 0019 is a plain diff without the header that `git am` needs, as 0018 is: so `git apply`.
git -C "$ROOT" apply --index "$here"/hand/0019-*.patch || { echo "does not apply: 0019: STOP" >&2; exit 1; }
git -C "$ROOT" commit -qm 'Each macro has its own section of opcode prototypes'
git -C "$ROOT" log --oneline | head -21
