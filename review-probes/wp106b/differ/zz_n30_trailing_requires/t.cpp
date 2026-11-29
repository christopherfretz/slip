#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T> concept C = __is_const(T);
#ifdef B
template <class T> void g(T) requires C<U<T>>;
#else
template <class T> void g(T) requires C<T>;
#endif
