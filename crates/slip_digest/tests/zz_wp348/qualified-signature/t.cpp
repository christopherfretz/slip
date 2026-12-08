#include "side.h"
// Review probe (WP-348, Kiln WP-4785): in a signature, a deferred
// unqualified call against the qualified call it would resolve to. Only
// side A defers; the key must differ.
namespace n { struct S {}; int f(S); }
using n::f;
#ifdef B
template<class T> auto k(T t) -> decltype(n::f(t));
#else
template<class T> auto k(T t) -> decltype(f(t));
#endif
