// std: c++20
#include "side.h"
// PR #61 re-check b, SF-A (mutant B6): `OperLookups::by_stmt` is written
// whole. The dependent range-for's definition-context operator set has two
// candidates on side A (`operator!=(Other, Other)` first, then
// `operator!=(lib::It, lib::It)`); side B drops the second and keeps the
// first. A digest reading only the first candidate calls `f` equal; clang
// accepts both sides.
namespace lib {
struct It { int *p; };
int &operator*(It);
It &operator++(It &);
struct R { It begin(); It end(); };
}
namespace app {
struct Other {};
bool operator!=(Other, Other);
#ifndef B
bool operator!=(lib::It, lib::It);
#endif
template <class T> void f(T &r) { for (auto &x : r) (void)x; }
}
