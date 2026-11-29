#include "x.h"
int f(legacy::d::Y &y, legacy::d::Q &q) { return y.v + q.v; }
int fa(legacy::d::A &a) { return a.v; }
int fz(legacy::Z &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
