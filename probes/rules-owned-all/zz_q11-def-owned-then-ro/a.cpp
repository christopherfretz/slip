#define DECL(n) int n();
namespace legacy {
#include "funcs.def"
}
#undef DECL
#include "dep.h"
int use() { return legacy::f1(); }
