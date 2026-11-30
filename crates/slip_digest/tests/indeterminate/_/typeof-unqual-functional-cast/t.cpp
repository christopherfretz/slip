#include "side.h"
// WP-106 FR1 (W1): functional cast U<T>(t) in decltype must be indeterminate while T(t) stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class T> auto f(T t) -> decltype(T(t));
template <class T> auto g(T t) -> decltype(U<T>(t));
