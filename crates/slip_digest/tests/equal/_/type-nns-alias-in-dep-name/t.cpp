#include "side.h"
// WP-106 item 4: namespace alias inside Nns of dependent name equals namespace.
namespace n { template <class T> struct Box { using x = int; }; } namespace al = n;
#ifdef B
template <class T> struct S { typename n::Box<T>::x m; };
#else
template <class T> struct S { typename al::Box<T>::x m; };
#endif
