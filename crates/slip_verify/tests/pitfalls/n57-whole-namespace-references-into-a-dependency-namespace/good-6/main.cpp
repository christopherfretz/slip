#include "new_dep.h"
#include "use.h"
namespace acme { int g(int x) { return x; } }
int user() { return g(1); }
