// std: c++20
#include "side.h"
// Review probe: the destroyed type sits in a befriended specialization's argument, read by the profile-spelling walk.
template<int N> struct X {};
int f(int);
#ifdef B
long f(long);
#endif
template <class T, auto I> struct It;
template <class T> struct M { friend struct It<T, sizeof(((X<8> *)nullptr)->~X<sizeof(sizeof(f(T())))>(), 0)>; };
