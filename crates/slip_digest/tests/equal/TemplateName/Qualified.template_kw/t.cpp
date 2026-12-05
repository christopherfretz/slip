#include "side.h"
// §4.6 TemplateName `Qualified.template_kw`: optional template keyword is sugar.
namespace n { template <class T> struct A {}; }
#ifdef B
template <class T> struct S { n::A<T> m; };
#else
template <class T> struct S { n::template A<T> m; };
#endif
