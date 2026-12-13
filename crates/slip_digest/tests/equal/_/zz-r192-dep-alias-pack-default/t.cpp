#include "side.h"
// Review probe (WP-5197 `written` / `is_defaulted`): a defaulted slot before
// a trailing parameter pack, empty pack, taken by default or written.
template<class T, class U, class... P> struct W {};
template<class T, class U = long, class... P> using Wa = W<T, U, P...>;
#ifdef B
template<class T> struct S { Wa<T, long> a; Wa<T, long, char> b; };
#else
template<class T> struct S { Wa<T> a; Wa<T, long, char> b; };
#endif
