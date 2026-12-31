#define BEGIN namespace legacy {
namespace legacy {
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
}
#include "dep.h"
int use(legacy::Gen &g) { return g.v; }
