#include "dep.h"
namespace acme { enum C {
#define X(n) n,
#include "colors.def"
}; }
int use() { return acme::Red; }
