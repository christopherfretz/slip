#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T> concept C = __is_const(T);
#ifdef B
template <class T> requires C<U<T>> void g(T);
#else
template <class T> requires C<T> void g(T);
#endif
