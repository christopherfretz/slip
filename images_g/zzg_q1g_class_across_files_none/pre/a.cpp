#include "x.h"
int f(legacy::S &s) { return s.v + legacy::w(); }
int fa(legacy::A &a) { return a.v; }
int fz(legacy::Z &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
