#include "x.h"
int f(legacy::Y &y, legacy::Q &q, legacy::A &a, legacy::Z &z) { return y.v + q.v + a.v + z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
