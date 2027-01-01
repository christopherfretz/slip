#!/usr/bin/env bash
# tree.sh ROOT RENAMES2 DIR
#
# The stand-in of the seventh pass: wide/sixth/tree.sh (the renames, the check of the tree id, the hand edits 1 to 7), then the
# hand edits 8 to 15 from hand/, each one commit. After make-wide.sh and prepare.sh of probes/wide-renames-2.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"
bash "$here/../sixth/tree.sh" "$@"
for p in "$here"/hand/000[89]-*.patch "$here"/hand/001?-*.patch; do
  sed '1a From: stand-in <stand-in@users.noreply.github.com>' "$p" | git -C "$ROOT" am -q --whitespace=nowarn ||
    { echo "does not apply: $(basename "$p"): STOP" >&2; exit 1; }
done
git -C "$ROOT" log --oneline | head -17
