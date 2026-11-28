#include "side.h"
// WP-106 FR1 (W3): reverse-order control (g first then f); type_memo must not over-refuse f.
template <class T> auto g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));
template <class T> auto f(T t) -> decltype(static_cast<T>(t));
