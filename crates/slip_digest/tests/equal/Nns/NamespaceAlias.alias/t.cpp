#include "side.h"
// §4.6 Nns `NamespaceAlias.alias`: two aliases for the same namespace.
namespace a { template <class T> void h(T); } namespace al1 = a; namespace al2 = a;
#ifdef B
template <class T> void f(T t) { al2::h(t); }
#else
template <class T> void f(T t) { al1::h(t); }
#endif
