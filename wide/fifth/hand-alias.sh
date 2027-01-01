#!/usr/bin/env bash
# hand-alias.sh ROOT
#
# The rename of the alias `clang::DomTreeNode`, which `slip rename` refuses (it takes no alias): every use is in
# one header. `llvm::DomTreeNodeBase` is another word and stays. One commit of the stand-in's repository.
set -euo pipefail
cd "$(realpath "$1")"
files="$(git grep -lw DomTreeNode -- src/clang build/tools/clang)"
[ "$files" = src/clang/include/clang/Analysis/Analyses/Dominators.h ] || { echo "other files: $files" >&2; exit 1; }
if git grep -nE 'llvm::DomTreeNode\b' -- src/clang; then echo "llvm's own name is used" >&2; exit 1; fi
sed -i 's/\bDomTreeNode\b/DomTreeNode_clang/g' "$files"
git add "$files"; git commit -qm 'The alias DomTreeNode of clang is DomTreeNode_clang'
git show --stat --format='%h %s' HEAD
