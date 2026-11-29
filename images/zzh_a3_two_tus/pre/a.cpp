namespace legacy { struct Y; }
#include "r.h"
int f(legacy::Y &y) { return y.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
