#include "side.h"
// WP-727: a default argument made at its use is no further default. The specialization's first declaration has one after the first use, its definition after the second.
template <class T> int t(T, int x = sizeof(T)) { return x; }
template <> int t<int>(int, int x);
int u() { return t(1); }
#ifdef B
template <> int t<int>(int, int x);
#endif
int v() { return t(1); }
template <> int t<int>(int, int x) { return x; }
int w() { return t(1) + t(1L); }
