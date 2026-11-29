#include "dep.h"
#define DECL(n) int n();
namespace legacy {
#include "funcs.def"
}
int use() { return legacy::f1(); }
