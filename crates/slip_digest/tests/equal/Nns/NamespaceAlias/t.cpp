#include "side.h"
// §4.6 Nns `NamespaceAlias`: namespace alias against namespace.
namespace a { template <class T> void h(T); } namespace al = a;
#ifdef B
template <class T> void f(T t) { a::h(t); }
#else
template <class T> void f(T t) { al::h(t); }
#endif
