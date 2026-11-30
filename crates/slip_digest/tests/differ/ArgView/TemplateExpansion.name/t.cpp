#include "side.h"
// §4.6 ArgView `TemplateExpansion.name`: Ps... against Qs....
template <template <class> class... Ps> struct X {};
#ifdef B
template <template <class> class... Ps> struct O { template <template <class> class... Qs> struct S { X<Qs...> m; }; };
#else
template <template <class> class... Ps> struct O { template <template <class> class... Qs> struct S { X<Ps...> m; }; };
#endif
