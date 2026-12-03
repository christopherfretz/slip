#include "side.h"
// WP-241 FR1 (review-241, Kiln WP-4018 variant): a qualified friend specialisation whose declarator holds a function-type parameter whose own parameter holds `sizeof(X)`: `X` binds to `n::X` on side A and to `::X` on side B (the same size). In a qualified friend the nested prototype parameter is the friend's too (Kiln spec/ast.md §18.3).
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
}
namespace m { struct FQ { friend void ::n::ftn<>(void (*)(int (*)[sizeof(X)])); }; }
