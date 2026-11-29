#include "side.h"
template <class T> using U = __typeof_unqual__(T);
template <class T> int h(T);
#ifdef B
template <class T> int g(T t) { return h<U<T>>(t); }
#else
template <class T> int g(T t) { return h<T>(t); }
#endif
template int g<const int>(const int);
