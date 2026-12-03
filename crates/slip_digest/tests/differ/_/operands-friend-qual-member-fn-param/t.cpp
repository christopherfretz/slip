#include "side.h"
// WP-260 (WP-241 re-check b N; T5 negative control): a qualified non-template
// member function friend (`friend void ::m::O::f(...)`). Kiln WP-4018 gives
// the friend its prototype parameter, but the friend's form is `Function`, not
// `Specialization`, so T5 must not fire on it.
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
}
namespace m { struct O { void f(int (*)[4]); }; }
namespace n { struct FQ { friend void ::m::O::f(int (*)[sizeof(X)]); }; }
