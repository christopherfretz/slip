namespace legacy {
#define ITEM(F) int F();
#include "list.inc"
#undef ITEM
}
int use() { return legacy::Gen(); }
