#include "x.h"
int f(legacy::v2::Y &y) { return y.v + legacy::w(); }
int fa(legacy::A &a) { return a.v; }
int fz(legacy::v3::Z &z) { return z.v; }
int ft(legacy::T &t) { return t.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
