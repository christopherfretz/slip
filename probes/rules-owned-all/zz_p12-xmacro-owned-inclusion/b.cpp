#include "dep.h"
namespace acme { enum C {
#define X(n) n,
#include "colors.def"
#undef X
}; }
int use() { return acme::Red; }
