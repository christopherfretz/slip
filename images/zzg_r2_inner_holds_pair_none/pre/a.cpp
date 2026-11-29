#include "x.h"
int f(legacy::v2::Y &y, legacy::d::D &d) { return y.v + d.v + legacy::d::dw(); }
int fa(legacy::A &a) { return a.v; }
int fz(legacy::Z &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
