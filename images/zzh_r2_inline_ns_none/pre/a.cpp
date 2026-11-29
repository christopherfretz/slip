#include "x.h"
int f(legacy::Y &y, legacy::Z &z) { return y.v + z.v + legacy::v1::I{}.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
