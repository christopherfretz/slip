#include "x.h"
namespace legacy {
struct B { int v; };
namespace v2 {
struct Y { int v; };
int w();
#include "close.h"
struct Z { int v; };
}
int f(legacy::v2::Y &y) { return y.v + legacy::v2::w(); }
int fb(legacy::B &b) { return b.v; }
int fz(legacy::Z &z) { return z.v; }
int f0(legacy::X0 &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
