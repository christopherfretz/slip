#include "x.h"
int f(legacy::Y &y, legacy::Z &z) { return y.v + z.v + legacy::FF{}.v + legacy::C{}.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
