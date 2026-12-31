#define NAME Old
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
int use(Old *g) { return g != nullptr; }
