#include "x.h"
int f(legacy::Y &y, legacy::Z &z) { return y.v + z.v + other::legacy::O{}.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
