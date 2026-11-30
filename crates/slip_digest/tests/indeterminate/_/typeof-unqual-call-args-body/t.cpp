#include "side.h"
// WP-106 FR1 (W2): write_args unit-level branch scans h<U<T>>(t) in function template body.
template <class T> using U = __typeof_unqual__(T);
template <class X, class T> int h(T);
template <class T> int f(T t) { return h<T>(t); }
template <class T> int g(T t) { return h<U<T>>(t); }
