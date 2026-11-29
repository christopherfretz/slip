#include "new_dep.h"
namespace acme { int g(int x) { return x; } }
using namespace acme;
int user() { return g(1) + (int)sizeof(Dep); }
int other() { return 2; }
