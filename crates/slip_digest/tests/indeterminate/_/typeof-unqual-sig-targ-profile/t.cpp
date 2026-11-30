#include "side.h"
// WP-106 FR2 (SF1 / p22): W2 signature decltype(h<U<T>>(t)).
template <class T> using U = __typeof_unqual__(T);
template <class T> int h(T);
template <class T> auto g(T t) -> decltype(h<U<T>>(t));
