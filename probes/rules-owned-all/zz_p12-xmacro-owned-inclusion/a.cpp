#include "dep.h"
namespace legacy { enum C {
#define X(n) n,
#include "colors.def"
#undef X
}; }
int use() { return legacy::Red; }
