#include "side.h"
// §4.6 TemplateName `DependentIdentifier.name`: T::template X against T::template Y.
template <template <class> class P> struct O {};
#ifdef B
template <class T> struct S { O<T::template Y> m; };
#else
template <class T> struct S { O<T::template X> m; };
#endif
