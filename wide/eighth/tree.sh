#!/usr/bin/env bash
# tree.sh ROOT RENAMES2 DIR
#
# The stand-in of the eighth pass: wide/seventh/tree.sh (the renames, the hand edits 1 to 15), then the hand edits 16 to 18 from
# hand/, each one commit. After make-wide.sh and prepare.sh of probes/wide-renames-2. 0018 is the plain diff of `slip rename`
# without the header that `git am` needs, so it goes in with `git apply`.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"
bash "$here/../seventh/tree.sh" "$@"
for p in "$here"/hand/001[67]-*.patch; do
  sed '1a From: stand-in <stand-in@users.noreply.github.com>' "$p" | git -C "$ROOT" am -q --whitespace=nowarn ||
    { echo "does not apply: $(basename "$p"): STOP" >&2; exit 1; }
done
git -C "$ROOT" apply --index "$here"/hand/0018-*.patch || { echo "does not apply: 0018: STOP" >&2; exit 1; }
git -C "$ROOT" commit -qm 'CallGraph and CallGraphNode of clang are CallGraph_clang and CallGraphNode_clang'
git -C "$ROOT" log --oneline | head -20
