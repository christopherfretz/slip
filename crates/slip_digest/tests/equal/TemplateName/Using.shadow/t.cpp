#include "side.h"
// §4.6 TemplateName `Using.shadow`: two using-shadows for one template.
namespace n { template <class T> struct A {}; } namespace b { using n::A; } using n::A;
#ifdef B
template <class T> struct S { b::A<T> m; };
#else
template <class T> struct S { A<T> m; };
#endif
