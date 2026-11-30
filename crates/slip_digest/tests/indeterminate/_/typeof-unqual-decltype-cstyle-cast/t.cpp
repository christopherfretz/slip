#include "side.h"
// WP-106 FR1 (W3): C-style cast (__typeof_unqual__(T))t in decltype must be indeterminate while (T)t stays determinate.
template <class T> auto f(T t) -> decltype((T)t);
template <class T> auto g(T t) -> decltype((__typeof_unqual__(T))t);
