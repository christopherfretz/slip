#!/bin/bash
# THROWAWAY, never a pin. Applies trial/front-end.patch to the front end of
# this checkout, on exactly the commit it was made for, and says what is
# built. Then runs its arguments, the build command.
set -euo pipefail
cd "$(dirname "$0")/.."
want=b82272cbc0
patch=$PWD/trial/front-end.patch
have=$(git -C kiln rev-parse HEAD)
[[ $have == "$want"* ]] || { echo "front end at $have, the patch is for $want" >&2; exit 1; }
if [ -z "$(git -C kiln status --porcelain --untracked-files=no)" ]; then
  git -C kiln apply --check "$patch"
  git -C kiln apply "$patch"
fi
cmp -s <(git -C kiln diff) "$patch" || { echo "the front end has other edits than the patch" >&2; exit 1; }
echo "front end $have + patch sha256 $(sha256sum < "$patch" | cut -d' ' -f1)"
exec "$@"
