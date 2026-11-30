#include "side.h"
// WP-106 FR1 (W3): f first then g; g must be indeterminate and f must remain determinate.
template <class T> auto f(T t) -> decltype(static_cast<T>(t));
template <class T> auto g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));
