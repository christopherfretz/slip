#include "dep.h"
#define DECL(n) int n();
namespace legacy {
#include "funcs.def"
}
#undef DECL
int use() { return legacy::f1() + dep_ns::f2(); }
