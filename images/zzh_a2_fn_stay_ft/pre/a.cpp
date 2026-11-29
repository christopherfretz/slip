#include "x.h"
int f(legacy::Z &z) { return z.v + legacy::P<int>{}.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
