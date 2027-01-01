#!/usr/bin/env bash
# apply-all2.sh REPO COMMIT DIR
#
# Applies the patches 00 to 07 of ../renames and then those of patches/, in the
# order of their numbers, to COMMIT of the stand-in's repository (prepare.sh) in
# a new worktree DIR, and prints the git tree id of the result.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
git -C "$1" worktree add -q --detach "$3" "$2"
for p in "$here"/../renames/patches/*.patch "$here"/patches/*.patch; do
  git -C "$3" apply --index "$p"; echo "applied $(basename "$p")"
done
echo "tree $(git -C "$3" write-tree)"
