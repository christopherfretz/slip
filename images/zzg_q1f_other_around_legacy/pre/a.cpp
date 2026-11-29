#include "x.h"
int f(other::legacy::Y &y) { return y.v + legacy::w(); }
int fa(legacy::A &a) { return a.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
