#include "side.h"
// WP-156 fix round 5 (the fifth review's r08): a specialisation's own row whose
// pattern holder is a parameter of a member function is held by the member
// instantiated from the parameter's context (Kiln's member map), not by the
// class: `make` in the parameter's bound binds `legacy::make` on side A and the
// global `make` once moved.
namespace legacy { template <class T> int make(T *); }
template <class T> unsigned make(T);
template <class T> struct G { static int f(char (&a)[sizeof(make((T *)0))]) { return sizeof(a); } };
#ifndef B
namespace legacy {
#else
namespace acme {
#endif
struct Y {};
int u = sizeof(&G<Y>::f);
}
