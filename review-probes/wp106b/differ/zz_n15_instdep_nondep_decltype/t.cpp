#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T> auto g(T t) -> decltype((void)static_cast<U<T> &>(t), 0);
#else
template <class T> auto g(T t) -> decltype((void)static_cast<T &>(t), 0);
#endif
