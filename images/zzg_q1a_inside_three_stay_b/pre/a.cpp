#include "x.h"
int f(legacy::v2::detail::Y &y) { return y.v + legacy::v2::detail::w(); }
int fb(legacy::B &b) { return b.v; }
int fz(legacy::Z &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
