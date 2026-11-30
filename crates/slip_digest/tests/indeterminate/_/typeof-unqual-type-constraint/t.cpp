#include "side.h"
// WP-106 FR2 (SF2 / n29): type-constraint C<U<T>> on template parameter.
template <class T> using U = __typeof_unqual__(T);
template <class V, class T> concept C = __is_const(T);
template <class T, C<U<T>> V> void g(T, V);
