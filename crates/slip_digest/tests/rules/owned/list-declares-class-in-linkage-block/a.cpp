namespace legacy {
extern "C++" {
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
}
}
int use(legacy::Gen *g) { return g != nullptr; }
