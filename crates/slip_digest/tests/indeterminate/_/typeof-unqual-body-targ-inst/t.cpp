#include "side.h"
// WP-106 FR2 (SF1 / p27): W2 body call h<U<T>>(t) with explicit instantiation g<const int>.
template <class T> using U = __typeof_unqual__(T);
template <class T> int h(T);
template <class T> int g(T t) { return h<U<T>>(t); }
template int g<const int>(const int);
