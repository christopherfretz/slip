#include "dep.h"
#define DECL(n) int n();
namespace acme {
#include "funcs.def"
}
int use() { return acme::f1(); }
