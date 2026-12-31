namespace acme {
#define ITEM(F) int F();
#include "list.inc"
#undef ITEM
}
int use() { return acme::Gen(); }
