#include "side.h"
// WP-106 FR2 (SF2 / n10): noexcept(__is_const(U<T>)).
template <class T> using U = __typeof_unqual__(T);
template <class T> void g(T) noexcept(__is_const(U<T>));
