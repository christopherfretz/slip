namespace acme {
#define ITEM(C) class C;
#include "list.inc"
#undef ITEM
}
namespace acme { class Gen { public: int v; }; }
int use(acme::Gen &g) { return g.v; }
