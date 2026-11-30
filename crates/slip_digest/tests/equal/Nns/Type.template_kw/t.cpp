#include "side.h"
// §4.6 Nns `Type.template_kw`: optional template keyword in qualifier is sugar.
namespace n { template <class T> struct A { using x = int; }; }
#ifdef B
template <class T> struct S { typename n::A<T>::x m; };
#else
template <class T> struct S { typename n::template A<T>::x m; };
#endif
