#include "side.h"
// WP-241 (Kiln WP-4018 variant): the friend specialisation of `operands-unread-t5-parameter` in a class template, instantiated: `X` binds to `n::X` on side A and to `::X` on side B (the same size).
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
template <class T> struct FT { friend void ftn<>(int (*)[sizeof(X)]); };
FT<int> ft;
}
