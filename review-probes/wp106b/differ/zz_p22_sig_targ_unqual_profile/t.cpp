#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T> int h(T);
#ifdef B
template <class T> auto g(T t) -> decltype(h<U<T>>(t));
#else
template <class T> auto g(T t) -> decltype(h<T>(t));
#endif
