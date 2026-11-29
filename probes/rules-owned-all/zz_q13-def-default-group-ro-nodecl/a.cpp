#include "dep.h"
namespace legacy { enum C {
#define X(n) n,
#include "colors.def"
}; }
int use() { return legacy::Red; }
