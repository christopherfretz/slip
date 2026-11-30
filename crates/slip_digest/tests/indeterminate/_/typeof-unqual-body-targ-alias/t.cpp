#include "side.h"
// WP-106 FR2 (SF1 / p21): W2 body call template arg h<U<T>>(t).
template <class T> using U = __typeof_unqual__(T);
template <class T> int h(T);
template <class T> int g(T t) { return h<U<T>>(t); }
