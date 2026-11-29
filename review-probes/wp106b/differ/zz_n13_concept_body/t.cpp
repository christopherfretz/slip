#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T> concept C = __is_const(T);
#ifdef B
template <class T> int g(T) { return C<U<T>>; }
#else
template <class T> int g(T) { return C<T>; }
#endif
