#include "side.h"
// §4.6 Nns `NamespaceAlias.ns`: aliases naming different namespaces.
namespace a { template <class T> void h(T); } namespace b { template <class T> void h(T); } namespace al1 = a; namespace al2 = b;
#ifdef B
template <class T> void f(T t) { al2::h(t); }
#else
template <class T> void f(T t) { al1::h(t); }
#endif
