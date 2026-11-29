#include "x.h"
int f(legacy::detail::v2::Y &y) { return y.v + legacy::detail::v2::w(); }
int fa(legacy::detail::A &a) { return a.v; }
int fz(legacy::Z &z, legacy::T &t) { return z.v + t.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
