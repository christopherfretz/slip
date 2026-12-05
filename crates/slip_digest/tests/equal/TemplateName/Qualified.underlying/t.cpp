#include "side.h"
// §4.6 TemplateName `Qualified.underlying`: qualified against using-declared.
namespace n { template <class T> struct A {}; } using n::A;
#ifdef B
template <class T> struct S { A<T> m; };
#else
template <class T> struct S { n::A<T> m; };
#endif
