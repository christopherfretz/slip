#include "dep.h"
#define DECL(n) int n();
namespace acme {
#include "funcs.def"
}
#undef DECL
#define DECL(n) int n##_v = 0;
namespace acme {
#include "funcs.def"
}
#undef DECL
int use() { return acme::f1() + acme::f1_v; }
