#include "side.h"
// WP-241 (Kiln WP-4018 variant): a friend specialisation whose declarator holds a function-type parameter whose own parameter holds `sizeof(X)`: `X` binds to `n::X` on side A and to `::X` on side B (the same size). Kiln adopts the nested prototype parameters too.
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
struct FN { friend void ftn<>(void (*)(int (*)[sizeof(X)])); };
}
