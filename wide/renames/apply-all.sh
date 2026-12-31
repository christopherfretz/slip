#!/usr/bin/env bash
# apply-all.sh REPO COMMIT DIR
#
# Applies every patch of patches/, in order, to COMMIT of the stand-in's
# repository in a new worktree DIR, and prints the git tree id of the result.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
git -C "$1" worktree add -q --detach "$3" "$2"
for p in "$here"/patches/*.patch; do git -C "$3" apply --index "$p"; echo "applied $(basename "$p")"; done
echo "tree $(git -C "$3" write-tree)"
