#include "side.h"
// WP-106 FR2 (SF2 / n09): noexcept(C<U<T>>).
template <class T> using U = __typeof_unqual__(T);
template <class T> concept C = __is_const(T);
template <class T> void g(T) noexcept(C<U<T>>);
