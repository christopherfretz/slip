#include "x.h"
int g(legacy::v2::Y &y) { return y.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
