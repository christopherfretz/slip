# the merge of the worktree's present sources with wip/622e, with the switches, in c2
set -e
cd $BUILD/wt/625; export GIT_INDEX_FILE=$BUILD/625-scratch/idx; cp "$(git rev-parse --git-path index)" $GIT_INDEX_FILE 2>/dev/null || git read-tree HEAD
git add -A crates; T=$(git write-tree); C=$(git commit-tree $T -p HEAD -m tmp); unset GIT_INDEX_FILE
M=$(git merge-tree --write-tree $C wip/622e); echo merge $M
mkdir -p $BUILD/625-scratch/mtree; find $BUILD/625-scratch/mtree -mindepth 1 -delete; git archive $M | tar -x -C $BUILD/625-scratch/mtree
