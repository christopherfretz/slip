#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T> concept C = __is_const(T);
#ifdef B
template <class T> auto g(T t) -> decltype(static_cast<_BitInt(8 + C<U<T>>)>(1));
#else
template <class T> auto g(T t) -> decltype(static_cast<_BitInt(8 + C<T>)>(1));
#endif
