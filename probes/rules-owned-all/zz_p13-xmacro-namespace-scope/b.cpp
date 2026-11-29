#include "dep.h"
#define DECL(n) int n();
namespace acme {
#include "funcs.def"
}
#undef DECL
int use() { return acme::f1() + dep_ns::f2(); }
