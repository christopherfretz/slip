#include "side.h"
// WP-106 item 3: S<int>::f(T) substituted as int equals void(S<int>::*)(int).
template <class T> struct S { void f(T); };
#ifdef B
decltype(&S<int>::f) v = &S<int>::f;
#else
void (S<int>::*v)(int) = &S<int>::f;
#endif
