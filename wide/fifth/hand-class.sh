#!/usr/bin/env bash
# hand-class.sh ROOT
#
# The rename of the forward declaration `class SourceMgr;` in namespace clang (AST/CommentSema.h), for when
# `slip rename` refuses it or does not end. Nothing in clang uses that declaration, so it is the only edit.
# It is renamed, not deleted: the steps file has a `rename` line, which needs the new name to be declared.
set -euo pipefail
cd "$(realpath "$1")"
f=src/clang/include/clang/AST/CommentSema.h
[ "$(grep -cx 'class SourceMgr;' "$f")" = 1 ] || { echo "not one declaration in $f" >&2; exit 1; }
sed -i 's/^class SourceMgr;$/class SourceMgr_clang;/' "$f"
grep -qx 'class SourceMgr_clang;' "$f"
git add "$f"; git commit -qm 'The declared class SourceMgr of clang is SourceMgr_clang'
git show --stat --format='%h %s' HEAD
