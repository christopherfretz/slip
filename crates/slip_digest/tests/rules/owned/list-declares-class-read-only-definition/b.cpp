#define BEGIN namespace acme {
namespace acme {
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
}
#include "dep.h"
int use(acme::Gen &g) { return g.v; }
