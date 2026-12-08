// std: c++20
#include "side.h"
// digest-kinds DeclExtent `order_exempt` (out, Kiln WP-4760): `h(S)` is first
// written as a friend in a class body on side A (exempt) and at namespace
// scope on side B (not exempt). The qualified call `::h(s)` cannot find the
// hidden friend on side A and converts to `h(int)`; on side B it calls `h(S)`
// (clang 19). The call's binding is `g`'s fact, so `g` differs, with `h(S)`'s
// added namespace-scope declaration and the copy constructor the by-value
// call uses.
struct S;
void h(int);
#ifdef B
void h(S);
#endif
struct S { friend void h(S); operator int() const; };
void g(S s) { ::h(s); }
