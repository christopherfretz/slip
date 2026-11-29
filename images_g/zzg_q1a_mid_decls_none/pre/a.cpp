#include "x.h"
int f(legacy::v2::detail::Y &y) { return y.v + legacy::v2::detail::w() + legacy::v2::detail::D{}.v + legacy::v2::detail::inner::I{}.v; }
int fb(legacy::B &b) { return b.v; }
int fz(legacy::Z &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
