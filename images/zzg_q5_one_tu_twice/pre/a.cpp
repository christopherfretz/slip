#include "x.h"
#define O
#include "x.h"
int f(legacy::Y &y, other::legacy::Y &oy) { return y.v + oy.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
