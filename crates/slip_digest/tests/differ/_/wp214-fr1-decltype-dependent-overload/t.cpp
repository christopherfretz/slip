#include "side.h"
// WP-214 fix round 1 (review): a base named by a dependent decltype; side B adds an overload of h visible at the definition, so S<int> initialises Q, not P.
struct P { P(); P(int); }; struct Q { Q(); Q(int); };
P h(long);
#ifdef B
Q h(int);
#endif
template<class T> struct S : P, Q { S() : decltype(h(T()))(1) {} };
