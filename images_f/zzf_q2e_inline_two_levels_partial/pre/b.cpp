#include "x.h"
int g(legacy::Y &y) { return y.v; }
int gt(legacy::T &t) { return t.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
