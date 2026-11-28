#include "new_dep.h"
#include "use.h"
namespace legacy { int g(int x) { return x; } }
int user() { return g(1); }
