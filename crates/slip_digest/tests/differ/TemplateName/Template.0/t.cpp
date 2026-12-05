#include "side.h"
// §4.6 TemplateName `Template.0`: A against K.
template <class T> struct A {}; template <class T> struct K {};
#ifdef B
template <class T> struct S { K<T> m; };
#else
template <class T> struct S { A<T> m; };
#endif
