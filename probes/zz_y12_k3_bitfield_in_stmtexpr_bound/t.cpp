#include "side.h"
template <class Q> using UQ = __typeof_unqual__(Q);
template <class V> struct W { static constexpr int v = __is_const(V) ? 1 : 2; };
#ifdef B
template <class T> constexpr int f() { using A = int[({ struct L { unsigned m : (__is_const(UQ<T>) ? 1 : 2) = 3; }; (int)L{}.m; })]; return sizeof(A); }
#else
template <class T> constexpr int f() { using A = int[({ struct L { unsigned m : (__is_const(T) ? 1 : 2) = 3; }; (int)L{}.m; })]; return sizeof(A); }
#endif
