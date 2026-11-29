#include "x.h"
int g(legacy::v2::Y &y) { return y.v; }
int gz(legacy::Z &z) { return z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
