namespace acme {
extern "C" int w() { return 1; }
int m() { return 2; }
}
#include "dep/d.h"
int u() { return dep_use() + acme::m(); }
