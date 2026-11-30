// std: c++20
#include "side.h"
// Review of PR #61 (Kiln WP-3706): a range-for in a template whose `!=` has a
// definition-context candidate (side A only) and an ADL template candidate.
// clang++-19 calls lib::operator!= on both sides (run: prints "lib"); g++-14
// calls app::operator!= on side A.
namespace lib { struct It { int *p; }; int &operator*(It); It &operator++(It &); template <class X> bool operator!=(X, X); struct R { It begin(); It end(); }; }
namespace app {
#ifndef B
bool operator!=(lib::It, lib::It);
#endif
template <class T> void f(T &r) { for (auto &x : r) (void)x; }
}
void use(lib::R &r) { app::f(r); }
