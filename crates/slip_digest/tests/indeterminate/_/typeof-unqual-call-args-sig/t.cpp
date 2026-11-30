#include "side.h"
// WP-106 FR1 (W2): decltype(h<U<T>>(t)) in signature must be indeterminate while decltype(h<T>(t)) stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class X, class T> X h(T);
template <class T> auto f(T t) -> decltype(h<T>(t));
template <class T> auto g(T t) -> decltype(h<U<T>>(t));
