#!/bin/bash
# usage: domut.sh <name> <file-rel> <cargo args...> ; mut/<name>.old, mut/<name>.new
name=$1; file=$2; shift 2
B=/Volumes/AgentWork/slip-helper/.build/review-191/b
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-191b
python3 -I $B/mut.py "$W/$file" $B/mut/$name.old $B/mut/$name.new || exit 1
git -C $W diff --stat
$B/waitrun.sh mut-$name.log "$@"
git -C $W checkout -- "$file"
git -C $W status --short
