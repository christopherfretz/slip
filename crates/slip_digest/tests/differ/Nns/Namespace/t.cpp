#include "side.h"
// §4.6 Nns `Namespace`: namespace qualifier against global.
template <class T> void h(T); namespace n { template <class T> void h(T); }
#ifdef B
template <class T> void f(T t) { ::h(t); }
#else
template <class T> void f(T t) { n::h(t); }
#endif
