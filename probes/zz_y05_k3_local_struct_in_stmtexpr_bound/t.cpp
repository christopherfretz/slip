#include "side.h"
template <class Q> using UQ = __typeof_unqual__(Q);
#ifdef B
template <class T> constexpr int f() { using A = int[({ struct L { UQ<T> m; }; __is_assignable(L&, const L&) ? 2 : 1; })]; return sizeof(A); }
#else
template <class T> constexpr int f() { using A = int[({ struct L { T m; }; __is_assignable(L&, const L&) ? 2 : 1; })]; return sizeof(A); }
#endif
