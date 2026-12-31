namespace acme {
#define ITEM(C) template <class T> class C;
#include "list.inc"
#undef ITEM
}
int use(acme::Gen<int> *g) { return g != nullptr; }
