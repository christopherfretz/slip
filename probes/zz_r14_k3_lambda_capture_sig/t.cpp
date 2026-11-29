#include "side.h"
int sel(int *);
double sel(const int *);
#ifdef B
template <class T> auto g(T t) -> decltype(sel([x = (__typeof_unqual__(T) *)0] { return x; }()));
#else
template <class T> auto g(T t) -> decltype(sel([x = (T *)0] { return x; }()));
#endif
