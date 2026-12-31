#define NAME New
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
int use(New *g) { return g != nullptr; }
