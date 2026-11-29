#include "side.h"
template <class T> using R = __typeof_unqual__(T) &;
#ifdef B
template <class T> auto g(T &t) -> decltype(static_cast<R<T>>(t));
#else
template <class T> auto g(T &t) -> decltype(static_cast<T &>(t));
#endif
