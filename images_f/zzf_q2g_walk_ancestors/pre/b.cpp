#include "x.h"
int g(legacy::v2::Y &y) { return y.v; }
int c2() { return legacy::v2::only2(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
