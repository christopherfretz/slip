#include "side.h"
// WP-106 FR2 (MF1 / n02): _Generic with type operand (no typeof) must not panic and must differ cleanly.
#ifdef B
template <class T> auto g(T t) -> decltype(_Generic(T, long: 1, default: 2.0));
#else
template <class T> auto g(T t) -> decltype(_Generic(T, int: 1, default: 2.0));
#endif
