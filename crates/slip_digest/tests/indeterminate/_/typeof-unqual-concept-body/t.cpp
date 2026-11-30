#include "side.h"
// WP-106 FR2 (SF2 / n13): concept-id C<U<T>> in function body.
template <class T> using U = __typeof_unqual__(T);
template <class T> concept C = __is_const(T);
template <class T> int g(T) { return C<U<T>>; }
