#include "x.h"
int f(legacy::v2::Y &y) { return y.v + legacy::v2::w(); }
int fa(legacy::A &a) { return a.v; }
int fz(legacy::Z &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
