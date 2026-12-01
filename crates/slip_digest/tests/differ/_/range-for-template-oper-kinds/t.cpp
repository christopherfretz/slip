// std: c++20
#include "side.h"
// PR #61 FR1 (N-1 variant): `OperLookups::by_stmt` captures all four
// range-for operators (`==`, `++`, `*`, in addition to `!=`). Removing any
// definition-context candidate changes the uninstantiated template's digest.
namespace lib {
struct It { int *p; };
}
namespace app_eq {
#ifndef B
bool operator==(lib::It, lib::It);
#endif
template <class T> void f_eq(T &r) { for (auto &x : r) (void)x; }
}
namespace app_inc {
#ifndef B
lib::It &operator++(lib::It &);
#endif
template <class T> void f_inc(T &r) { for (auto &x : r) (void)x; }
}
namespace app_deref {
#ifndef B
int &operator*(lib::It);
#endif
template <class T> void f_deref(T &r) { for (auto &x : r) (void)x; }
}
