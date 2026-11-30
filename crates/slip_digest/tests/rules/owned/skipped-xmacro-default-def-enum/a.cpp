#define DECL(n) void n();
namespace legacy {
#include "funcs.def"
}
#include "dep.h"
void u() { legacy::f1(); (void)dep_ns::E_f1; }
