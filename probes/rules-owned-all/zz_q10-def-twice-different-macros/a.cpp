#include "dep.h"
#define DECL(n) int n();
namespace legacy {
#include "funcs.def"
}
#undef DECL
#define DECL(n) int n##_v = 0;
namespace legacy {
#include "funcs.def"
}
#undef DECL
int use() { return legacy::f1() + legacy::f1_v; }
