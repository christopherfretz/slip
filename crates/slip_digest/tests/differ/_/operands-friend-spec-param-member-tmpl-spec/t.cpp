#include "side.h"
// WP-241 FR1 (review-241, Kiln WP-4018 variant): a qualified friend that names a specialisation of a member function template, whose prototype parameter holds `sizeof(X)`: `X` binds to `n::X` on side A and to `::X` on side B (the same size).
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
}
namespace m { struct O { template <class T> void mt(T); }; }
namespace n { struct FM { friend void ::m::O::mt<>(int (*)[sizeof(X)]); }; }
