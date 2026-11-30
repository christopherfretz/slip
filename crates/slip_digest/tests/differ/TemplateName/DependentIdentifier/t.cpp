#include "side.h"
// §4.6 TemplateName `DependentIdentifier`: dependent template argument against ttp.
template <template <class> class P> struct O {};
#ifdef B
template <class T, template <class> class P> struct S { O<P> m; };
#else
template <class T, template <class> class P> struct S { O<T::template X> m; };
#endif
