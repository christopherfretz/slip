#include "x.h"
int f(legacy::Y &y, legacy::Z &z) { return y.v + z.v + legacy::Y2{}.m(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
