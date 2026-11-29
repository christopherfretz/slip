#include "x.h"
int h(legacy::Y &y) { return y.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
