#include "x.h"
int g(legacy::v2::Y &y) { return y.v; }
int gs(legacy::S &s) { return s.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
