#!/usr/bin/env bash
# tree.sh ROOT RENAMES2 DIR
#
# After make-wide.sh and prepare.sh: the renames (apply-all2.sh of probes/wide-renames-2, its checkout is RENAMES2, in the
# new worktree DIR), the check of the tree id, one commit of it on ROOT, then the seven hand patches of the fifth pass.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")" REN="$(realpath "$2")" DIR="$(realpath -m "$3")" WANT=aec9457238d3c38eafdb4c214726fc7741f71931
bash "$REN/wide/renames2/apply-all2.sh" "$ROOT" HEAD "$DIR" | tail -2
got="$(git -C "$DIR" write-tree)"
[ "$got" = "$WANT" ] || { echo "tree $got, not $WANT: STOP" >&2; exit 1; }
c="$(git -C "$ROOT" commit-tree "$got" -p HEAD -m 'The twenty names are renamed')"
git -C "$ROOT" merge -q --ff-only "$c"
# The published patches have no `From:` line, and git am takes none without an author: it is put back on the way in.
for p in "$here"/../fifth/hand/000?-*.patch; do
  sed '1a From: stand-in <stand-in@users.noreply.github.com>' "$p" | git -C "$ROOT" am -q --whitespace=nowarn ||
    { echo "does not apply: $(basename "$p"): STOP" >&2; exit 1; }
done
git -C "$ROOT" log --oneline | head -9
