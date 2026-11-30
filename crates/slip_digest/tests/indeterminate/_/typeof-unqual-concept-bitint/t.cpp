#include "side.h"
// WP-106 FR2 (WA1 / n14 / Kiln WP-3736): nested DependentBitInt width profile inside decltype(static_cast<...>(1)).
template <class T> using U = __typeof_unqual__(T);
template <class T> concept C = __is_const(T);
template <class T> auto g(T t) -> decltype(static_cast<_BitInt(8 + C<U<T>>)>(1));
