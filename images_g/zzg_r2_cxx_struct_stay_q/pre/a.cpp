#include "x.h"
int f(legacy::Y &y, legacy::Q &q) { return y.v + q.v; }
int fa(legacy::A &a) { return a.v; }
int fz(legacy::Z &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
