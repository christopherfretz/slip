#include "side.h"
// WP-214 variant: a base named by `decltype(h(1))`; side B adds a better overload of h, so the decltype names Q, not P: the same spelling, another base.
struct P { P(); P(int); }; struct Q { Q(); Q(int); };
P h(long);
#ifdef B
Q h(int);
#endif
template<class T> struct S : P, Q { S() : decltype(h(1))(1) {} };
