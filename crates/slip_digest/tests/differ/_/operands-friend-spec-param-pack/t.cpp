#include "side.h"
// WP-241 FR1 (review-241, Kiln WP-4018 variant): a friend specialisation in a class template whose declarator holds `sizeof(X)` beside a parameter pack: `X` binds to `n::X` on side A and to `::X` on side B (the same size).
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class... T> void fv(T...) {}
template <class... U> struct FP { friend void fv<>(int (*)[sizeof(X)], U...); };
FP<int, char> fp;
}
