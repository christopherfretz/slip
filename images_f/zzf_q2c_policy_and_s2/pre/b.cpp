#include "x.h"
int g(legacy::v2::Y &y) { return y.v; }
int gp(legacy::P &p) { return p.v + legacy::s2(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
