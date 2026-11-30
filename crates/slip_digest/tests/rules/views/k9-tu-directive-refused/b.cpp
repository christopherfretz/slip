#include "new_dep.h"
namespace acme { int g(int); }
using namespace acme;
int u() { return g(1); }
__attribute__((address_space(1))) int z;
