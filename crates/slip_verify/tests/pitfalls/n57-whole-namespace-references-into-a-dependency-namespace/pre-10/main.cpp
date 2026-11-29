#include "new_dep.h"
namespace legacy { int g(int x) { return x; } }
using namespace legacy;
using namespace acme;
int user() { return g(1) + (int)sizeof(Dep); }
