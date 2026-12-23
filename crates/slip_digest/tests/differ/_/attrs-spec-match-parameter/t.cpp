#include "side.h"
// §10.1 rule: a parameter of the first explicit specialisation holds the primary template's attribute (WP-616).
#ifdef B
template <class T> int h(T *p __attribute__((nonnull))) { return p ? 1 : 0; }
#else
template <class T> int h(T *p) { return p ? 1 : 0; }
#endif
template <> int h<int>(int *p) { return p ? 1 : 0; }
