#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T> auto g(T t) -> decltype(_Generic(U<T>, int: 1, default: 2.0));
#else
template <class T> auto g(T t) -> decltype(_Generic(T, int: 1, default: 2.0));
#endif
