#include "side.h"
template <class T> void h(T) noexcept(__is_same(T, int));
#ifdef B
template <class T> void g(T) noexcept(__is_same(__typeof_unqual__(T), int));
#else
template <class T> void g(T) noexcept(__is_same(T, int));
#endif
