#include "side.h"
// §4.6 TemplateName `DependentIdentifier.nns`: T::template X against U::template X.
template <template <class> class P> struct O {};
#ifdef B
template <class T, class U> struct S { O<U::template X> m; };
#else
template <class T, class U> struct S { O<T::template X> m; };
#endif
