namespace legacy {
#define ITEM(C) template <class T> class C;
#include "list.inc"
#undef ITEM
}
int use(legacy::Gen<int> *g) { return g != nullptr; }
