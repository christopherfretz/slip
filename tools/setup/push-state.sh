#!/bin/bash
# push-state.sh <worktree> <name>: pushes the worktree's HEAD to wip/<name>, after a scan of every added line and commit message that the remote
# does not have yet. Never another branch, never forced. PRIVATE_WORDS: an extended regular expression of names that must not be public
# (people, agents, hosts, trackers); it has no default here, because this file is public, and without it nothing is pushed.
set -u; : "${PRIVATE_WORDS:?set it to the names that must not be public}"; w=$1 n=${2#wip/}; cd "$w" || exit 2
case "$n" in ''|*[!A-Za-z0-9._-]*) echo "bad name: $n"; exit 2;; esac
[ -z "$(git status --porcelain --untracked-files=no --ignore-submodules)" ] || { echo "refused: edits are not committed"; git status --short --ignore-submodules | head; exit 1; }
git fetch -q origin main || exit 2; b=$(git merge-base HEAD origin/main)
hits=$({ git log --format=%B HEAD --not --remotes=origin; git diff "$b" HEAD -- . ':(exclude)kiln' | grep '^+'; } | grep -nE "/Volumes/|(^|[^A-Za-z0-9._])/(build|root|home)/|$PRIVATE_WORDS")
[ -z "$hits" ] || { echo "refused, private words:"; echo "$hits" | cut -c1-200 | head -20; exit 1; }
git push origin "HEAD:refs/heads/wip/$n" 2>&1 | tail -1; h=$(git rev-parse HEAD)
[ "$(git ls-remote origin "refs/heads/wip/$n" | cut -f1)" = "$h" ] && echo "pushed wip/$n $h" || { echo "NOT pushed"; exit 1; }
