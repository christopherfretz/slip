#include "side.h"
// §4.6 Nns `Namespace.ns`: namespace a against namespace b.
namespace a { template <class T> void h(T); } namespace b { template <class T> void h(T); }
#ifdef B
template <class T> void f(T t) { b::h(t); }
#else
template <class T> void f(T t) { a::h(t); }
#endif
