#include "side.h"
// Review probe (WP-348, Kiln WP-4785): the same deferred calls on both
// sides, in a body and in a signature; side B only re-spaces them. The bit
// is set on both sides, so the sides stay equal.
namespace n { struct S {}; int f(S); }
using n::f;
#ifdef B
template<class T> int h(T t) { return f( t ); }
template<class T> auto k(T t) -> decltype(f( t ));
#else
template<class T> int h(T t) { return f(t); }
template<class T> auto k(T t) -> decltype(f(t));
#endif
