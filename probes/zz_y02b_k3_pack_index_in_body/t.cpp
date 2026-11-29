#include "side.h"
template <class Q> using UQ = __typeof_unqual__(Q);
#ifdef B
template <class T, class... Ts> int f(Ts... ts) { using R = decltype(ts...[__is_const(UQ<T>) ? 0 : 1]); return sizeof(R); }
#else
template <class T, class... Ts> int f(Ts... ts) { using R = decltype(ts...[__is_const(T) ? 0 : 1]); return sizeof(R); }
#endif
