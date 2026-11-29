#include "side.h"
template <class Q> using UQ = __typeof_unqual__(Q);
template <class V> struct W { static constexpr int v = __is_const(V) ? 1 : 2; };
#ifdef B
template <class T> constexpr int f() { using A = int[([]<class U = UQ<T>>() { return __is_const(U) ? 1 : 2; }())]; return sizeof(A); }
#else
template <class T> constexpr int f() { using A = int[([]<class U = T>() { return __is_const(U) ? 1 : 2; }())]; return sizeof(A); }
#endif
