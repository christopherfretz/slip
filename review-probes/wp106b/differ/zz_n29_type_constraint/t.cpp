#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class V, class T> concept C = __is_const(T);
#ifdef B
template <class T, C<U<T>> V> void g(T, V);
#else
template <class T, C<T> V> void g(T, V);
#endif
