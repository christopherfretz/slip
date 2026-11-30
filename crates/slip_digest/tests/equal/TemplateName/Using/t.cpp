#include "side.h"
// §4.6 TemplateName `Using`: using-declared template against qualified.
namespace n { template <class T> struct A {}; } using n::A;
#ifdef B
template <class T> struct S { n::A<T> m; };
#else
template <class T> struct S { A<T> m; };
#endif
