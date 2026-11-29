#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T> void g(T) noexcept(__is_const(U<T>));
#else
template <class T> void g(T) noexcept(__is_const(T));
#endif
