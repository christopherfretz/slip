#define DECL(n) void n();
namespace acme {
#include "funcs.def"
}
#include "dep.h"
void u() { acme::f1(); (void)dep_ns::names[0]; }
