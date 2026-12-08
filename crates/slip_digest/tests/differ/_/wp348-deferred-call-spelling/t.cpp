#include "side.h"
// WP-348 (Kiln WP-4785): both calls are unqualified with a type-dependent argument, so both defer lookup to instantiation and both write `CallExpr.bits-dependent-callee-lookup` set. Only the spelling differs, `f(t)` against `g(t)`, in a body (`h`) and in a signature (`k`); the callee is still compared.
namespace n { struct S {}; int f(S); int g(S); }
int plain; // a non-signature owner for the row test's control
#ifdef B
template<class T> int h(T t) { return g(t); }
template<class T> auto k(T t) -> decltype(g(t));
#else
template<class T> int h(T t) { return f(t); }
template<class T> auto k(T t) -> decltype(f(t));
#endif
