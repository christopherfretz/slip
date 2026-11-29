#define DECL(n) int n();
namespace acme {
#include "funcs.def"
}
#undef DECL
#include "dep.h"
int use() { return acme::f1(); }
