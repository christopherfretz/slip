#include "side.h"
// §4.3 TypeView `Auto.keyword`: auto against decltype(auto).
#ifdef B
template <class T> decltype(auto) f(T);
#else
template <class T> auto f(T);
#endif
