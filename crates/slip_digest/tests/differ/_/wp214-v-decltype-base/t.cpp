#include "side.h"
// WP-214 variant: a base named by `decltype` in a pattern mem-initializer (Type with no `ident`): decltype(p()) vs decltype(q()).
struct P { P(); P(int); }; struct Q { Q(); Q(int); };
P p(); Q q();
#ifdef B
template<class T> struct S : P, Q { S() : decltype(q())(1) {} };
#else
template<class T> struct S : P, Q { S() : decltype(p())(1) {} };
#endif
