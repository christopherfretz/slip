#!/bin/bash
# scope.sh <kiln>: where a name first met in `struct X *` can be found.
# Each line: the code, then for every compiler and standard ok or no.
K=$1; T=$(mktemp -d)
t() {
    printf '%s\n' "$1" > "$T/t.cpp"
    r=
    for s in 17 20 23; do
        for c in clang++-19 g++ "$K"; do
            "$c" -std=c++$s -x c++ -fsyntax-only "$T/t.cpp" > /dev/null 2>&1 && r+=' ok' || r+=' no'
        done
        r+=' |'
    done
    printf '%s  %s\n' "$r" "$1"
}
echo ' clang gcc kiln at C++17 | C++20 | C++23'
F='void f() { struct Q *p;'
t "$F Q *x; }"
t "$F } Q *x;"
N='namespace legacy { struct A { struct N; }; } struct legacy::A::N { struct Y *p;'
t "$N }; legacy::Y *x;"
t "$N }; ::Y *x;"
t "$N }; legacy::A::Y *x;"
t "$N Y *q; };"
t 'namespace n { void g(struct P *); } n::P *x;'
t 'namespace n { void g(struct P *); } ::P *x;'
t 'namespace n { struct R *h(); } n::R *x;'
t 'namespace n { struct R *h(); } ::R *x;'
t 'void f() { void g(struct P *); P *x; }'
t 'void f() { void g(struct P *); } P *x;'
rm -f "$T/t.cpp"; rmdir "$T"
