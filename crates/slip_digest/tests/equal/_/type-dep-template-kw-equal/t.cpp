#include "side.h"
// WP-106 item 4: optional template keyword on non-dependent template name is equal.
namespace n { template <class T> struct Box {}; }
#ifdef B
template <class T> struct S { typename n::Box<T> m; };
#else
template <class T> struct S { typename n::template Box<T> m; };
#endif
