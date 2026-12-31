namespace acme {
extern "C++" {
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
}
}
int use(acme::Gen *g) { return g != nullptr; }
