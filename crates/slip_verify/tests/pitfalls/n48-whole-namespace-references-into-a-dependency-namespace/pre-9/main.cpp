#include "new_dep.h"
#include "a.h"
#include "b.h"
namespace legacy { int g(int x) { return x; } }
int user() { return g(1) + (int)sizeof(Dep); }
