#include "side.h"
template <class T> using U = __typeof_unqual__(T);
struct S {
#ifdef B
  template <class T> explicit(__is_const(U<T>)) S(T);
#else
  template <class T> explicit(__is_const(T)) S(T);
#endif
};
