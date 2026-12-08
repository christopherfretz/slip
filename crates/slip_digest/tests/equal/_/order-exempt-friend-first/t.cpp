// std: c++20
#include "side.h"
// digest-kinds DeclExtent `order_exempt` (out, Kiln WP-4760): `h` is first
// written as a friend in a class body on side A (exempt) and at namespace
// scope on side B (not exempt); both sides declare it at namespace scope
// before `g`, so `g` calls the same `h`. Declaration order is not digested
// (digest §1 rule 2), and the flag is where `h` was first written.
#ifdef B
void h(int);
struct S { friend void h(int); };
#else
struct S { friend void h(int); };
void h(int);
#endif
void g() { h(1); }
