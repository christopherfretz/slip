#include "x.h"
int f(legacy::Y &y, legacy::Z &z) { return y.v + z.v + int(legacy::E::e1) + int(legacy::EC::c1); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
