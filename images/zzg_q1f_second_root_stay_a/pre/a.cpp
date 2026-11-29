#include "x.h"
int f(legacy::v2::Y &y) { return y.v + legacy::w(); }
int fa(legacy::A &a) { return a.v; }
int fb(legacy::B &b) { return b.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
