#include "dep.h"
namespace acme { int mine(); }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
