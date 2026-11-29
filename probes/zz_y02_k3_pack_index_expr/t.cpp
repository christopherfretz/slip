#include "side.h"
template <class Q> using UQ = __typeof_unqual__(Q);
#ifdef B
template <class T, class... Ts> auto g(T, Ts... ts) -> decltype(ts...[__is_const(UQ<T>) ? 0 : 1]);
#else
template <class T, class... Ts> auto g(T, Ts... ts) -> decltype(ts...[__is_const(T) ? 0 : 1]);
#endif
