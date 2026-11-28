#include "new_dep.h"
namespace legacy { int g(int x) { return x; } }
using namespace legacy;
int user() { return g(1); }
