// std: c++20
#include "side.h"
// Review of PR #61 (Kiln WP-3706 at the pin, `OperLookups::by_stmt`
// Unsupported): a dependent range-for's `!=` is looked up at the template's
// definition ([temp.dep.candidate]); side B removes the definition-context
// `operator!=`, so `app::f<lib::R>` is ill-formed on side B only. Control: the
// same operator written in `app::g`.
namespace lib { struct It { int *p; }; int &operator*(It); It &operator++(It &); struct R { It begin(); It end(); }; }
namespace app {
#ifndef B
bool operator!=(lib::It, lib::It);
#endif
template <class T> void f(T &r) { for (auto &x : r) (void)x; }
template <class T> bool g(T a, T b) { return a != b; }
}
#ifdef PROOF
void use(lib::R &r) { app::f(r); }
#endif
