#include "side.h"
// WP-106 FR2 (SF2 / n15): instantiation-dependent non-type-dependent decltype.
template <class T> using U = __typeof_unqual__(T);
template <class T> auto g(T t) -> decltype((void)static_cast<U<T> &>(t), 0);
