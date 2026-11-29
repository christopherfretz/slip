#include "side.h"
template <class T> int h(T);
#ifdef B
template <class T> auto g(T t) -> decltype(h<__typeof_unqual__(T *)>(t));
#else
template <class T> auto g(T t) -> decltype(h<T *>(t));
#endif
