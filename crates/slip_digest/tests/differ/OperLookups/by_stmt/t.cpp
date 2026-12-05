// std: c++20
#include "side.h"
// §9.5 OperLookups `by_stmt` (PR #61 FR1, N-1; Kiln WP-3706): a dependent
// range-for's definition-context operator candidates (`!=`, `==`, `++`, `*`)
// are read into `CXXForRangeStmt`. Removing the definition-context `operator!=`
// changes `app::f`'s digest (just as `app::g` changes via `by_expr`).
namespace lib {
struct It { int *p; };
int &operator*(It);
It &operator++(It &);
struct R { It begin(); It end(); };
}
namespace app {
#ifndef B
bool operator!=(lib::It, lib::It);
#endif
template <class T> void f(T &r) { for (auto &x : r) (void)x; }
template <class T> bool g(T a, T b) { return a != b; }
}
