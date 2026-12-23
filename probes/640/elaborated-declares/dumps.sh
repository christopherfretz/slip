#!/bin/bash
# dumps.sh <kiln>: the declarations and declaration statements that clang's
# and Kiln's AST dumps list, per program. Implicit members and addresses are
# left out. "parent" marks a class listed outside its semantic context.
cd "$(dirname "$0")" || exit 1
for f in *.cpp; do
    echo "## $f"
    echo '-- clang'
    clang++-19 -std=c++20 -w -fsyntax-only -Xclang -ast-dump "$f" |
        sed -n '/<'"$f"':/,$p' | grep -E '(Decl|Stmt) ' | grep -v ' implicit ' |
        sed -E 's/0x[0-9a-f]+ ?//g; s/<[^>]*> ?//; s/(line:[0-9]+|col):[0-9]+(:[0-9]+)? ?//g'
    echo '-- kiln'
    "$1" -x c++ -std=c++20 -w -fsyntax-only -fdump-ast=ids "$f" | grep -E '(Decl|Stmt) '
done
