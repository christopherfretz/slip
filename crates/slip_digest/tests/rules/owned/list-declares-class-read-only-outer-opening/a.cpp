#define NS legacy
#include "open.inc"
namespace in {
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
}
}
int use(legacy::in::Gen *g) { return g != nullptr; }
