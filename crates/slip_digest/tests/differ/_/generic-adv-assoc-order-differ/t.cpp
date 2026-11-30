#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 6 / MF1: reversed _Generic association order):
// Both type-control and expr-control with `default` first vs `default` last must
// not panic and must differ cleanly.
#ifdef B
template <class T> auto g_type(T) -> decltype(_Generic(T, default: 2.0, int: 1));
template <class T> auto g_expr(T t) -> decltype(_Generic(t, default: 2.0, int: 1));
#else
template <class T> auto g_type(T) -> decltype(_Generic(T, int: 1, default: 2.0));
template <class T> auto g_expr(T t) -> decltype(_Generic(t, int: 1, default: 2.0));
#endif
