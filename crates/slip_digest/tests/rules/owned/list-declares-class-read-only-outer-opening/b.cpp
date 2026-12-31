#define NS acme
#include "open.inc"
namespace in {
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
}
}
int use(acme::in::Gen *g) { return g != nullptr; }
