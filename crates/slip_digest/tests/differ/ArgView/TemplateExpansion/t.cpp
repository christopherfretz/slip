#include "side.h"
// §4.6 ArgView `TemplateExpansion`: pack expansion against single template.
template <template <class> class... Ps> struct X {};
#ifdef B
template <template <class> class P, template <class> class... Ps> struct S { X<P> m; };
#else
template <template <class> class P, template <class> class... Ps> struct S { X<Ps...> m; };
#endif
