#include "side.h"
// WP-241 (Kiln WP-4018 variant): a friend specialisation whose declarator holds a function-type parameter whose own parameter holds `sizeof(X)`: `X` binds to `n::X` on side A and to `::X` on side B (the same size). Kiln adopts only the friend's own prototype parameters: in an unqualified friend the nested parameter keeps the class as its context (Kiln spec/ast.md §18.3; a qualified friend's is the friend's, `operands-friend-spec-param-qual-nested`).
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
struct FN { friend void ftn<>(void (*)(int (*)[sizeof(X)])); };
}
