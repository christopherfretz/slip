#include "side.h"
// WP-106 item 3: S<int>::f(T) substituted as int equals void(S<int>::*)(int).
template <class T> struct S { using M = void (S::*)(T); void f(T); }; S<int> keep;
#ifdef B
S<int>::M v = &S<int>::f;
#else
void (S<int>::*v)(int) = &S<int>::f;
#endif
